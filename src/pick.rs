//! Files and folders that the person chooses, and pictures from the clipboard. The window goes on in the meantime.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// On its way. It ends with nothing if the person has changed their mind.
pub struct Pick(Receiver<Result<Vec<PathBuf>, String>>);

pub enum Picked {
    NotYet,
    Files(Vec<PathBuf>),
    Failed(String),
}

impl Pick {
    fn work(ctx: &egui::Context, job: impl FnOnce() -> Result<Vec<PathBuf>, String> + Send + 'static) -> Pick {
        let (say, hear) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = say.send(job());
            ctx.request_repaint();
        });
        Pick(hear)
    }

    /// These two have to be called on the main thread, where a Mac makes its dialogs.
    pub fn files(title: &str, folder: &str, ctx: &egui::Context) -> Pick {
        let mut asked = rfd::AsyncFileDialog::new().set_title(title);
        if std::path::Path::new(folder).is_dir() {
            asked = asked.set_directory(folder);
        }
        let asked = asked.pick_files();
        Pick::work(ctx, || Ok(crate::keep::wait_for(asked).into_iter().flatten().map(|f| f.path().into()).collect()))
    }

    pub fn folder(title: &str, ctx: &egui::Context) -> Pick {
        let asked = rfd::AsyncFileDialog::new().set_title(title).pick_folder();
        Pick::work(ctx, || Ok(crate::keep::wait_for(asked).into_iter().map(|f| f.path().into()).collect()))
    }

    pub fn picture(image: std::sync::Arc<egui::ColorImage>, ctx: &egui::Context) -> Pick {
        Pick::work(ctx, move || {
            let rgba: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
            crate::send::keep_picture(image.resolution(), &rgba).map(|f| vec![f])
        })
    }

    pub fn look(&self) -> Picked {
        match self.0.try_recv() {
            Ok(Ok(files)) => Picked::Files(files),
            Ok(Err(e)) => Picked::Failed(e),
            Err(TryRecvError::Empty) => Picked::NotYet,
            Err(TryRecvError::Disconnected) => Picked::Files(vec![]),
        }
    }
}
