//! A browser beside a chat, for the page that a project shows on this computer. The system draws it: WebKit on a Mac,
//! WebView2 on Windows. It lies on top of our window, so it goes away whenever something of ours has to be there.

use crate::hand::Slot;
use crate::settings::{tr, Lang};
use egui::Rect;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// As wide as most phones are for a page.
pub const PHONE: f32 = 390.0;
/// How often a server that does not answer is asked again.
const AGAIN: Duration = Duration::from_secs(2);
/// After this long without anything from the page, a line says so.
const SLOW: Duration = Duration::from_secs(12);

/// What a page tells us.
#[derive(Default)]
struct Told {
    url: String,
    title: String,
    loading: bool,
    /// Something of the page has arrived since it was asked for.
    arrived: bool,
}

/// Where a page is.
#[derive(Clone, PartialEq, Debug)]
pub enum State {
    /// Nobody has said where to go.
    Empty,
    /// Nothing answers at this address on this computer yet.
    Silent(String),
    Asking,
    Shown,
    /// The system has no browser for us.
    Trouble(String),
}

pub struct Page {
    /// What stands in the field.
    pub field: String,
    /// The person writes in it, so it stays as it is.
    pub writes: bool,
    /// What is wrong with the words in the field.
    pub wrong: bool,
    /// Only as wide as a phone.
    pub narrow: bool,
    goal: String,
    state: State,
    told: Arc<Mutex<Told>>,
    /// The answer of a server on this computer, and when it was asked.
    asked: Option<(Instant, Arc<Mutex<Option<bool>>>)>,
    /// An address that the browser is to open next.
    load: Option<String>,
    since: Instant,
    view: Option<wry::WebView>,
    /// Where it lies, in pixels. `None` while it is hidden.
    lies: Option<[i32; 4]>,
    /// The place for it in this frame.
    place: Option<Rect>,
    looked: Instant,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            field: String::new(),
            writes: false,
            wrong: false,
            narrow: false,
            goal: String::new(),
            state: State::Empty,
            told: Default::default(),
            asked: None,
            load: None,
            since: Instant::now(),
            view: None,
            lies: None,
            place: None,
            looked: Instant::now(),
        }
    }
}

impl Page {
    pub fn state(&self) -> &State {
        &self.state
    }

    /// What the person has written. `false` if that is no address.
    pub fn go_to_field(&mut self, ctx: &egui::Context) -> bool {
        match address(&self.field) {
            Some(url) => {
                self.go(&url, ctx);
                true
            }
            None => {
                self.wrong = true;
                false
            }
        }
    }

    pub fn go(&mut self, url: &str, ctx: &egui::Context) {
        let Some(url) = address(url) else { return };
        (self.field, self.writes, self.wrong) = (url.clone(), false, false);
        self.goal = url;
        self.since = Instant::now();
        if is_here(&self.goal) {
            self.ask(ctx);
            if !matches!(self.state, State::Silent(_)) {
                self.state = State::Asking;
            }
        } else {
            self.open();
        }
    }

    fn open(&mut self) {
        self.asked = None;
        self.since = Instant::now();
        self.load = Some(self.goal.clone());
        self.state = State::Shown;
        *self.told.lock().unwrap() = Told { url: self.goal.clone(), loading: true, ..Default::default() };
    }

    /// Whether anybody listens at this address. The browser itself would only show an empty page.
    fn ask(&mut self, ctx: &egui::Context) {
        let answer = Arc::new(Mutex::new(None));
        self.asked = Some((Instant::now(), answer.clone()));
        let (url, ctx) = (self.goal.clone(), ctx.clone());
        std::thread::spawn(move || {
            *answer.lock().unwrap() = Some(answers(&url));
            ctx.request_repaint();
        });
    }

    /// Call while it is on the screen.
    pub fn look(&mut self, ctx: &egui::Context) {
        if let Some((when, answer)) = &self.asked {
            let (when, answer) = (*when, *answer.lock().unwrap());
            match answer {
                Some(true) => self.open(),
                Some(false) => {
                    self.state = State::Silent(self.goal.clone());
                    if when.elapsed() >= AGAIN {
                        self.ask(ctx);
                    } else {
                        ctx.request_repaint_after(AGAIN - when.elapsed());
                    }
                }
                None => {}
            }
        }
        // Many pages change their address without loading anything.
        if self.state == State::Shown && self.looked.elapsed() > Duration::from_millis(500) {
            self.looked = Instant::now();
            if let Some(url) = self.view.as_ref().and_then(|v| v.url().ok()).filter(|u| is_web(u)) {
                self.told.lock().unwrap().url = url;
            }
        }
        if !self.writes && self.state == State::Shown {
            self.field.clone_from(&self.told.lock().unwrap().url);
        }
    }

    /// Whether the system draws it, seen or not.
    pub fn is_made(&self) -> bool {
        self.view.is_some()
    }

    /// Nobody has looked at it for a while: it gives its memory back, and loads again when it is seen.
    pub fn sleep(&mut self) {
        if let Some(url) = self.url() {
            self.goal = url;
            self.load = Some(self.goal.clone());
        }
        (self.view, self.lies) = (None, None);
    }

    pub fn title(&self) -> String {
        self.told.lock().unwrap().title.clone()
    }

    pub fn is_loading(&self) -> bool {
        self.state == State::Asking || self.state == State::Shown && self.told.lock().unwrap().loading
    }

    /// Everything of it is there.
    pub fn is_loaded(&self) -> bool {
        let told = self.told.lock().unwrap();
        self.state == State::Shown && told.arrived && !told.loading
    }

    /// It was asked for long ago, and nothing has come.
    pub fn is_slow(&self) -> bool {
        self.state == State::Shown && !self.told.lock().unwrap().arrived && self.since.elapsed() > SLOW
    }

    /// The address that is shown, for the browser of the person.
    pub fn url(&self) -> Option<String> {
        match &self.state {
            State::Empty => None,
            State::Shown => Some(self.told.lock().unwrap().url.clone()).filter(|u| is_web(u)),
            _ => Some(self.goal.clone()),
        }
    }

    pub fn back(&self) {
        let _ = self.view.as_ref().map(|v| v.go_back());
    }

    pub fn forward(&self) {
        let _ = self.view.as_ref().map(|v| v.go_forward());
    }

    pub fn can_go(&self) -> (bool, bool) {
        let Some(view) = self.view.as_ref().filter(|_| self.state == State::Shown) else { return (false, false) };
        (view.can_go_back().unwrap_or(false), view.can_go_forward().unwrap_or(false))
    }

    pub fn again(&mut self, ctx: &egui::Context) {
        match self.url() {
            // What the server says now counts, also when it is gone.
            Some(url) if is_here(&url) || self.is_slow() => self.go(&url, ctx),
            Some(_) => {
                let _ = self.view.as_ref().map(|v| v.reload());
            }
            None => {}
        }
    }

    /// The page may lie here in this frame.
    pub fn lie(&mut self, place: Rect) {
        let phone = Rect::from_center_size(place.center(), egui::Vec2::new(PHONE.min(place.width()), place.height()));
        self.place = Some(if self.narrow { phone } else { place });
    }

    /// Puts the page where it was drawn, or away. Makes it first if it has to.
    pub fn settle(&mut self, window: &impl raw_window_handle::HasWindowHandle, ctx: &egui::Context, web: &mut wry::WebContext, covered: bool, lang: Lang) {
        let place = self.place.take().filter(|_| self.state == State::Shown && !covered);
        let scale = ctx.pixels_per_point();
        let place = place.map(|r| [r.left(), r.top(), r.width(), r.height()].map(|v| (v * scale).round() as i32)).filter(|p| p[2] > 0 && p[3] > 0);
        if let Some(url) = self.load.take_if(|_| place.is_some()) {
            match &self.view {
                Some(view) => {
                    let _ = view.load_url(&url);
                }
                None => match build(&url, bounds(place.unwrap_or_default()), window, ctx, web, &self.told) {
                    Ok(view) => {
                        crate::os::web::pass_on_keys();
                        self.view = Some(view);
                        self.lies = place;
                    }
                    Err(e) => {
                        let words = if cfg!(windows) { tr(lang, "Windows의 WebView2를 쓸 수 없어요", "WebView2 of Windows is not available") } else { tr(lang, "이 컴퓨터의 웹 화면을 쓸 수 없어요", "The web view of this computer is not available") };
                        self.state = State::Trouble(format!("{words} ({e})"));
                        return;
                    }
                },
            }
        }
        let Some(view) = &self.view else { return };
        if place == self.lies {
            return;
        }
        if let Some(place) = place {
            let _ = view.set_bounds(bounds(place));
        }
        if place.is_some() != self.lies.is_some() {
            let _ = view.set_visible(place.is_some());
            if place.is_none() {
                let _ = view.focus_parent();
            }
        }
        self.lies = place;
    }

    /// Whether the person sees it now.
    pub fn is_seen(&self) -> bool {
        self.view.is_some() && self.lies.is_some()
    }

    /// Something has come, and it does not get ready.
    pub fn takes_long(&self, than: Duration) -> bool {
        self.state == State::Shown && self.told.lock().unwrap().arrived && self.since.elapsed() > than
    }

    /// The site that is really there now, whatever was asked for last.
    pub fn site(&self) -> Option<String> {
        site_of(&self.view.as_ref()?.url().ok()?)
    }

    /// Runs something in the page. The answer is JSON.
    pub fn run(&self, script: &str) -> Option<Slot<String>> {
        let answer = Slot::default();
        let to = answer.clone();
        self.view.as_ref()?.evaluate_script_with_callback(script, move |text| *to.lock().unwrap() = Some(text)).ok()?;
        Some(answer)
    }

    /// A JPEG of what it shows.
    pub fn picture(&self) -> Option<Slot<Result<Vec<u8>, String>>> {
        let answer = Slot::default();
        crate::os::web::picture(self.view.as_ref()?, answer.clone());
        Some(answer)
    }

    /// The person has clicked on something of ours: the keys go there again.
    pub fn give_back_keys(&self) {
        if let Some(view) = self.view.as_ref().filter(|_| self.lies.is_some()) {
            let _ = view.focus_parent();
        }
    }
}

fn bounds(p: [i32; 4]) -> wry::Rect {
    wry::Rect { position: wry::dpi::PhysicalPosition::new(p[0], p[1]).into(), size: wry::dpi::PhysicalSize::new(p[2] as u32, p[3] as u32).into() }
}

fn build(url: &str, bounds: wry::Rect, window: &impl raw_window_handle::HasWindowHandle, ctx: &egui::Context, web: &mut wry::WebContext, told: &Arc<Mutex<Told>>) -> wry::Result<wry::WebView> {
    let (loads, names, wake, wake2) = (told.clone(), told.clone(), ctx.clone(), ctx.clone());
    wry::WebViewBuilder::new_with_web_context(web)
        .with_url(url)
        .with_bounds(bounds)
        .with_focused(false)
        .with_accept_first_mouse(true)
        .with_back_forward_navigation_gestures(true)
        // Only pages of the web: no files of this computer, and no other programs.
        .with_navigation_handler(|url| is_web(&url) || url == "about:blank" || url == "about:srcdoc" || url.starts_with("blob:http"))
        // A page may not open windows by itself. Its links to a new tab open in the browser of the person.
        .with_new_window_req_handler(|url, _| {
            if is_web(&url) {
                crate::services::open_page(&url);
            }
            wry::NewWindowResponse::Deny
        })
        .with_download_started_handler(|_, _| false)
        .with_document_title_changed_handler(move |title| {
            names.lock().unwrap().title = title;
            wake2.request_repaint();
        })
        .with_on_page_load_handler(move |event, url| {
            let mut told = loads.lock().unwrap();
            told.loading = matches!(event, wry::PageLoadEvent::Started);
            told.arrived = true;
            if is_web(&url) {
                told.url = url;
            }
            wake.request_repaint();
        })
        .build_as_child(window)
}

/// The name of the computer and the port in a web address, without the name of a user in front of it.
fn host_of(url: &str) -> Option<(String, Option<u16>)> {
    let rest = url.split_once("://")?.1;
    let place = rest.split(['/', '?', '#', '\\']).next()?;
    let place = place.rsplit_once('@').map_or(place, |p| p.1);
    let (host, port) = match place.strip_prefix('[') {
        Some(six) => six.split_once(']').map(|(h, p)| (h, p.strip_prefix(':')))?,
        None => place.split_once(':').map_or((place, None), |(h, p)| (h, Some(p))),
    };
    if host.is_empty() {
        return None;
    }
    let port = match port.filter(|p| !p.is_empty()) {
        Some(p) => Some(p.parse().ok()?),
        None => None,
    };
    Some((host.trim_end_matches('.').to_lowercase(), port))
}

/// What the person allows as one: "https://example.com", or "http://localhost:3000". As a page itself writes it.
pub fn site_of(url: &str) -> Option<String> {
    let scheme = url.split_once("://")?.0.to_lowercase();
    let usual = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let (host, port) = host_of(url)?;
    let host = if host.contains(':') { format!("[{host}]") } else { host };
    Some(match port.filter(|p| *p != usual) {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

pub fn is_web(url: &str) -> bool {
    let is = |scheme: &str| url.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme));
    is("http://") || is("https://")
}

fn is_this_computer(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host == "::1" || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

/// Whether this computer itself would answer.
pub fn is_here(url: &str) -> bool {
    is_web(url) && host_of(url).is_some_and(|(host, _)| is_this_computer(&host))
}

/// In the same house. There the pages mostly have no certificate.
fn is_near(host: &str) -> bool {
    is_this_computer(host) || host.ends_with(".local") || host.ends_with(".test") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private())
}

/// What the person means with these words: "3000", "localhost:3000/a", "example.com". `None` if it is no address.
pub fn address(words: &str) -> Option<String> {
    let words = words.trim();
    if words.is_empty() || words.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let port = words.strip_prefix(':').unwrap_or(words);
    if port.split('/').next()?.parse::<u16>().is_ok_and(|p| p > 0) {
        return Some(format!("http://localhost:{port}"));
    }
    let url = if is_web(words) {
        words.to_string()
    } else {
        // "javascript:…" and "file:…" have a word with a colon in front as well, but no number after it.
        let (host, _) = host_of(&format!("http://{words}"))?;
        if !host.contains('.') && !is_this_computer(&host) {
            return None;
        }
        format!("{}://{words}", if is_near(&host) { "http" } else { "https" })
    };
    let (host, _) = host_of(&url)?;
    // Servers name this as the place where they listen. Nobody can go there.
    Some(if host == "0.0.0.0" { url.replacen("0.0.0.0", "localhost", 1) } else { url })
}

fn answers(url: &str) -> bool {
    let Some((host, port)) = host_of(url) else { return false };
    let port = port.unwrap_or(if url.starts_with("https") { 443 } else { 80 });
    // Names below "localhost" are not known to every system.
    let host = if host.ends_with(".localhost") { "localhost".into() } else { host };
    let Ok(places) = (host.as_str(), port).to_socket_addrs() else { return false };
    places.into_iter().any(|p| TcpStream::connect_timeout(&p, Duration::from_millis(700)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_addresses() {
        for (words, url) in [
            ("3000", "http://localhost:3000"),
            (":5173/a?b", "http://localhost:5173/a?b"),
            ("localhost:3000", "http://localhost:3000"),
            (" http://0.0.0.0:8000/ ", "http://localhost:8000/"),
            ("127.0.0.1:80", "http://127.0.0.1:80"),
            ("[::1]:3000", "http://[::1]:3000"),
            ("192.168.0.7:3000", "http://192.168.0.7:3000"),
            ("example.com/a", "https://example.com/a"),
            ("HTTPS://Example.com", "HTTPS://Example.com"),
        ] {
            assert_eq!(address(words).as_deref(), Some(url), "{words}");
        }
        for words in ["", "hello", "two words.com", "javascript:alert(1)", "file:///etc/passwd", "data:text/html,a", "ftp://example.com", "http://", "localhost:99999", "0"] {
            assert_eq!(address(words), None, "{words}");
        }
    }

    #[test]
    fn only_this_computer_is_here() {
        assert!(is_here("http://localhost:3000/a") && is_here("https://app.localhost") && is_here("http://127.0.0.1") && is_here("http://[::1]:80"));
        // Names that only look like it.
        assert!(!is_here("http://localhost@example.com") && !is_here("http://localhost.example.com") && !is_here("http://127.0.0.1.example.com") && !is_here("file://localhost/a"));
    }

    #[test]
    fn a_site_is_named_as_the_page_names_it() {
        for (url, site) in [
            ("https://Example.com:443/a?b#c", "https://example.com"),
            ("http://localhost:3000/a", "http://localhost:3000"),
            ("https://me@example.com/", "https://example.com"),
            ("http://[::1]:80/", "http://[::1]"),
            ("https://example.com.evil.org/example.com", "https://example.com.evil.org"),
        ] {
            assert_eq!(site_of(url).as_deref(), Some(site), "{url}");
        }
        assert_eq!(site_of("about:blank").or(site_of("file:///etc/passwd")), None);
    }

    #[test]
    fn a_server_answers_or_not() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", server.local_addr().unwrap().port());
        assert!(answers(&url));
        drop(server);
        assert!(!answers(&url));
    }
}
