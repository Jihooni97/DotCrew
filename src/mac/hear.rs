//! The microphone and the speech recognition of the Mac. Whatever the Mac can turn into words by itself stays on it.
//! Everything here is used on the main thread. Other threads only hand over sound and news.

use crate::settings::{tr, Lang};
use crate::voice::{Heard, Joint, Trouble, Wake};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, Bool, NSObjectProtocol};
use objc2::{msg_send, sel, AnyThread};
use objc2_avf_audio::{AVAudioEngine, AVAudioPCMBuffer, AVAudioTime};
use objc2_foundation::{ns_string, NSBundle, NSError, NSLocale, NSString};
use objc2_speech::{
    SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionResult, SFSpeechRecognitionTask, SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus,
};
use std::ptr::NonNull;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

/// Comes from other threads.
enum News {
    Allowed(bool),
    /// From this attempt: the words, whether the sentence has ended, and whether the attempt has.
    Words(u32, String, bool, bool),
    Failed(u32, String, isize),
}

/// The sound goes into this one.
struct Request(Retained<SFSpeechAudioBufferRecognitionRequest>);
// SAFETY: Apple's own example adds the sound from the audio thread, while the main thread ends the request.
unsafe impl Send for Request {}

#[derive(PartialEq, Clone, Copy)]
enum Stage {
    AsksForSpeech,
    AsksForSound,
    Listens,
    Ends,
    Over,
}

pub struct Ear {
    stage: Stage,
    lang: Lang,
    wake: Wake,
    to: Sender<News>,
    from: Receiver<News>,
    recognizer: Option<Retained<SFSpeechRecognizer>>,
    engine: Option<Retained<AVAudioEngine>>,
    request: Arc<Mutex<Option<Request>>>,
    task: Option<Retained<SFSpeechRecognitionTask>>,
    /// Recognition ends now and then by itself, for example after a pause. Then the next attempt begins.
    attempt: u32,
    began: Instant,
    joint: Joint,
}

/// Without these texts macOS would end the app instead of asking. A program that was started without its bundle has none.
fn may_ask() -> bool {
    ["NSMicrophoneUsageDescription", "NSSpeechRecognitionUsageDescription"].iter().all(|key| NSBundle::mainBundle().objectForInfoDictionaryKey(&NSString::from_str(key)).is_some())
}

/// 0 is not asked yet, 3 is allowed.
fn sound_status(device: &AnyClass) -> isize {
    // SAFETY: a class method of AVCaptureDevice since macOS 10.14. "soun" is AVMediaTypeAudio.
    unsafe { msg_send![device, authorizationStatusForMediaType: ns_string!("soun")] }
}

impl Ear {
    pub fn new(lang: Lang, wake: Wake) -> Ear {
        let (to, from) = channel();
        wake();
        Ear {
            stage: Stage::AsksForSpeech,
            lang,
            wake,
            to,
            from,
            recognizer: None,
            engine: None,
            request: Arc::default(),
            task: None,
            attempt: 0,
            began: Instant::now(),
            joint: Joint::default(),
        }
        .asked()
    }

    fn asked(mut self) -> Ear {
        if !may_ask() {
            let _ = self.to.send(News::Failed(0, "bundle".into(), 0));
            return self;
        }
        self.ask_for_speech();
        self
    }

    fn answers(&self) -> impl Fn(bool) + Clone + 'static {
        let (to, wake) = (self.to.clone(), self.wake.clone());
        move |yes| {
            let _ = to.send(News::Allowed(yes));
            wake();
        }
    }

    fn ask_for_speech(&mut self) {
        let tell = self.answers();
        // SAFETY: the app has the text that macOS shows with the question. The block may run on any thread.
        unsafe {
            match SFSpeechRecognizer::authorizationStatus() {
                SFSpeechRecognizerAuthorizationStatus::NotDetermined => {
                    SFSpeechRecognizer::requestAuthorization(&RcBlock::new(move |status| tell(status == SFSpeechRecognizerAuthorizationStatus::Authorized)))
                }
                status => tell(status == SFSpeechRecognizerAuthorizationStatus::Authorized),
            }
        }
    }

    fn ask_for_sound(&mut self) {
        let tell = self.answers();
        let Some(device) = AnyClass::get(c"AVCaptureDevice") else { return tell(false) };
        match sound_status(device) {
            0 => {
                let block = RcBlock::new(move |yes: Bool| tell(yes.as_bool()));
                // SAFETY: as above.
                unsafe { msg_send![device, requestAccessForMediaType: ns_string!("soun"), completionHandler: &*block] }
            }
            status => tell(status == 3),
        }
    }

    /// Everything is allowed: begins to listen.
    fn begin(&mut self) -> Result<(), Trouble> {
        let recognizer = recognizer(self.lang).ok_or(Trouble::Language)?;
        // SAFETY: a plain question.
        if !unsafe { recognizer.isAvailable() } {
            return Err(Trouble::Language);
        }
        self.recognizer = Some(recognizer);
        self.attempt();
        self.turn_on()
    }

    /// The next stretch of speech, up to a pause or the longest that the system takes.
    fn attempt(&mut self) {
        let Some(recognizer) = &self.recognizer else { return };
        self.attempt += 1;
        self.began = Instant::now();
        let (attempt, to, wake) = (self.attempt, self.to.clone(), self.wake.clone());
        let block = RcBlock::new(move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
            // SAFETY: macOS hands over one of the two, or both, and they live at least as long as this call.
            unsafe {
                if let Some(result) = result.as_ref() {
                    let ends = result.isFinal();
                    let has_paused = result.respondsToSelector(sel!(speechRecognitionMetadata)) && result.speechRecognitionMetadata().is_some();
                    let _ = to.send(News::Words(attempt, result.bestTranscription().formattedString().to_string(), ends || has_paused, ends));
                } else if let Some(error) = error.as_ref() {
                    let _ = to.send(News::Failed(attempt, error.domain().to_string(), error.code()));
                }
            }
            wake();
        });
        // SAFETY: the request is new, and gets its sound only after this.
        unsafe {
            let request = SFSpeechAudioBufferRecognitionRequest::new();
            request.setShouldReportPartialResults(true);
            request.setRequiresOnDeviceRecognition(recognizer.supportsOnDeviceRecognition());
            // Since macOS 13.
            if request.respondsToSelector(sel!(setAddsPunctuation:)) {
                request.setAddsPunctuation(true);
            }
            self.task = Some(recognizer.recognitionTaskWithRequest_resultHandler(&request, &block));
            *self.request.lock().unwrap() = Some(Request(request));
        }
    }

    fn turn_on(&mut self) -> Result<(), Trouble> {
        self.turn_off();
        let request = self.request.clone();
        let tap = RcBlock::new(move |sound: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
            if let Some(Request(request)) = &*request.lock().unwrap() {
                // SAFETY: the sound lives as long as this call, and the request keeps what it needs.
                unsafe { request.appendAudioPCMBuffer(sound.as_ref()) };
            }
        });
        // SAFETY: AppKit's exceptions become errors here. Without a microphone the format is empty, and a tap on it would raise one.
        let result = objc2::exception::catch(std::panic::AssertUnwindSafe(|| unsafe {
            let engine = AVAudioEngine::new();
            let input = engine.inputNode();
            let format = input.outputFormatForBus(0);
            if format.sampleRate() <= 0.0 || format.channelCount() == 0 {
                return None;
            }
            input.installTapOnBus_bufferSize_format_block(0, 2048, Some(&format), RcBlock::as_ptr(&tap));
            engine.prepare();
            engine.startAndReturnError().is_ok().then_some(engine)
        }));
        self.engine = result.ok().flatten();
        self.engine.is_some().then_some(()).ok_or(Trouble::NoMicrophone)
    }

    /// The orange light of the Mac goes out.
    fn turn_off(&mut self) {
        if let Some(engine) = self.engine.take() {
            // SAFETY: the tap was put there with the engine.
            let _ = objc2::exception::catch(std::panic::AssertUnwindSafe(|| unsafe {
                engine.inputNode().removeTapOnBus(0);
                engine.stop();
            }));
        }
    }

    pub fn stop(&mut self) {
        self.turn_off();
        match self.request.lock().unwrap().take() {
            // SAFETY: no more sound comes.
            Some(Request(request)) if self.stage == Stage::Listens => unsafe { request.endAudio() },
            // Nothing was said yet.
            _ => drop(self.to.send(News::Failed(self.attempt, String::new(), 0))),
        }
        self.stage = Stage::Ends;
        (self.wake)();
    }

    pub fn news(&mut self) -> Vec<Heard> {
        let mut heard = Vec::new();
        while let Ok(one) = self.from.try_recv() {
            match (one, self.stage) {
                (_, Stage::Over) => {}
                (News::Allowed(true), Stage::AsksForSpeech) => {
                    self.stage = Stage::AsksForSound;
                    self.ask_for_sound();
                }
                (News::Allowed(true), Stage::AsksForSound) => {
                    self.stage = Stage::Listens;
                    heard.push(self.begin().map_or_else(Heard::Trouble, |_| Heard::Ready));
                }
                (News::Allowed(false), Stage::AsksForSpeech) => heard.push(Heard::Trouble(Trouble::Speech)),
                (News::Allowed(false), Stage::AsksForSound) => heard.push(Heard::Trouble(Trouble::Microphone)),
                (News::Allowed(_), _) => {}
                (News::Words(attempt, text, pauses, ends), stage) if attempt == self.attempt => {
                    heard.push(Heard::Words(self.joint.hears(&text, pauses)));
                    if ends {
                        self.goes_on(stage, &mut heard);
                    }
                }
                (News::Failed(attempt, domain, code), stage) if attempt == self.attempt => match trouble(&domain, code) {
                    Some(t) if stage != Stage::Ends => heard.push(Heard::Trouble(t)),
                    // Right at the start it would only fail again and again.
                    None if stage == Stage::Listens && self.began.elapsed() < Duration::from_secs(1) => heard.push(Heard::Trouble(Trouble::Other)),
                    _ => self.goes_on(stage, &mut heard),
                },
                _ => {}
            }
        }
        // Other headphones, for example: the engine stops, and begins again with what is there now.
        // SAFETY: a plain question.
        if self.stage == Stage::Listens && self.engine.as_ref().is_some_and(|e| unsafe { !e.isRunning() }) {
            if let Err(t) = self.turn_on() {
                heard.push(Heard::Trouble(t));
            }
        }
        if heard.iter().any(|h| matches!(h, Heard::Trouble(_) | Heard::End)) {
            self.stage = Stage::Over;
            self.turn_off();
        }
        heard
    }

    /// An attempt is over. As long as the person speaks, the next one begins.
    fn goes_on(&mut self, stage: Stage, heard: &mut Vec<Heard>) {
        if stage == Stage::Listens {
            self.joint.close();
            self.attempt();
        } else {
            heard.push(Heard::End);
        }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.turn_off();
        self.request.lock().unwrap().take();
        if let Some(task) = self.task.take() {
            // SAFETY: a plain call. What still comes finds nobody.
            unsafe { task.cancel() };
        }
    }
}

/// Whether the sound stays on this Mac. Only asked once, because it takes a moment.
fn stays_here(lang: Lang) -> bool {
    static KNOWN: Mutex<Vec<(Lang, bool)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap();
    if let Some((_, stays)) = known.iter().find(|(l, _)| *l == lang) {
        return *stays;
    }
    // SAFETY: a plain question, also before the person has allowed anything.
    let stays = recognizer(lang).is_some_and(|r| unsafe { r.supportsOnDeviceRecognition() });
    known.push((lang, stays));
    stays
}

pub fn tip(lang: Lang) -> &'static str {
    if stays_here(lang) {
        tr(lang, "말로 입력하기\n소리는 이 Mac 안에서만 글로 바뀌고 저장되지 않아요", "Speak instead of typing\nThe sound becomes text on this Mac only and is not kept")
    } else {
        tr(lang, "말로 입력하기\n소리를 Apple로 보내 글로 바꿔요. DotCrew는 저장하지 않아요", "Speak instead of typing\nApple turns the sound into text on its servers. DotCrew does not keep it")
    }
}

fn recognizer(lang: Lang) -> Option<Retained<SFSpeechRecognizer>> {
    let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), if lang == Lang::Ko { ns_string!("ko-KR") } else { ns_string!("en-US") });
    // SAFETY: a plain call.
    unsafe { SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale) }
}

/// `None` is only a pause, or nothing that was understood.
fn trouble(domain: &str, code: isize) -> Option<Trouble> {
    match (domain, code) {
        ("bundle", _) => Some(Trouble::Other),
        // Dictation is turned off for this Mac, or the words of this language are not on it yet.
        ("kLSRErrorDomain", 201 | 102) | ("kAFAssistantErrorDomain", 1101) => Some(Trouble::Language),
        _ => None,
    }
}

/// Where the person can change it.
pub fn settings_page(trouble: Trouble) -> Option<&'static str> {
    match trouble {
        Trouble::Microphone => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Microphone"),
        Trouble::Speech => Some("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_SpeechRecognition"),
        Trouble::NoMicrophone => Some("x-apple.systempreferences:com.apple.Sound-Settings.extension?input"),
        Trouble::Language => Some("x-apple.systempreferences:com.apple.Keyboard-Settings.extension"),
        Trouble::Other => None,
    }
}

/// Listens for so many seconds and prints what comes. For `--hear`.
#[cfg(debug_assertions)]
pub fn report(seconds: u64) {
    use objc2_foundation::{NSDate, NSRunLoop};
    let lang = if std::env::var("DOTCREW_LANG").is_ok_and(|l| l == "en") { Lang::En } else { Lang::Ko };
    let begin = Instant::now();
    println!("stays on this Mac: {}", stays_here(lang));
    let mut ear = Ear::new(lang, Arc::new(|| {}));
    let mut stopped = false;
    while begin.elapsed() < Duration::from_secs(seconds + 5) {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.1));
        for one in ear.news() {
            println!("{:5.1} {one:?}", begin.elapsed().as_secs_f32());
            if matches!(one, Heard::End | Heard::Trouble(_)) {
                return;
            }
        }
        if !stopped && begin.elapsed() > Duration::from_secs(seconds) {
            println!("{:5.1} stops", begin.elapsed().as_secs_f32());
            stopped = true;
            ear.stop();
        }
    }
    println!("no end came");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests run without a bundle. A question of macOS would end them here.
    #[test]
    fn nothing_is_asked_without_a_bundle() {
        assert!(!may_ask());
        let mut ear = Ear::new(Lang::Ko, Arc::new(|| {}));
        assert_eq!(ear.news(), [Heard::Trouble(Trouble::Other)]);
        assert!(ear.engine.is_none() && ear.news().is_empty());
    }

    #[test]
    fn a_pause_is_no_trouble() {
        assert_eq!(trouble("kAFAssistantErrorDomain", 1110), None);
        assert_eq!(trouble("kLSRErrorDomain", 201), Some(Trouble::Language));
    }
}
