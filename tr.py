import sys
def sub(p,a,b):
    s=open(p,newline='').read(); assert s.count(a)==1,(p,a); open(p,'w',newline='').write(s.replace(a,b))
p='src/screen.rs'
sub(p,'    let mode = shell.mode();\n    let tells = mode.inter','''    let mode = shell.mode();
    {
        static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let gap = LAST.lock().unwrap().replace(std::time::Instant::now()).map_or(0, |l| l.elapsed().as_millis());
        let n = ui.input(|i| i.events.iter().filter(|e| matches!(e, egui::Event::PointerButton { pressed: true, .. })).count());
        let double = ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        if n > 0 || pressed || released || double || gap > 250 {
            eprintln!("T {now:.3} gap {gap} presses {n} pressed {pressed} released {released} double {double} over {} at {row},{column} was {:?} popup {}", resp.contains_pointer(), eye.clicks, egui::Popup::is_any_open(ui.ctx()));
        }
    }
    let tells = mode.inter''')
sub(p,'            Event::Copy => match shell.marked() {','            Event::Copy => match { let m = shell.marked(); eprintln!("T copy {m:?} at {:.3}", ui.input(|i| i.time)); m } {')
