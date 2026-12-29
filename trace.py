import re
def sub(p,a,b,n=1):
    s=open(p,newline='',encoding='utf-8').read().replace('\r\n','\n'); assert s.count(a)==1,(p,a); open(p,'w',newline='',encoding='utf-8').write(s.replace(a,b))
sub('src/side.rs','                room.panes = next;\n','                room.panes = next;\n                eprintln!("T dropped {}", room.panes.is_divided());\n')
sub('src/ui.rs','    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {\n        let ctx = ui.ctx().clone();\n','''    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        {
            static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
            let gap = LAST.lock().unwrap().replace(std::time::Instant::now()).map_or(0, |l| l.elapsed().as_millis());
            eprintln!("F {gap} {}", (frame.info().cpu_usage.unwrap_or(0.0) * 1000.0) as u32);
        }
''')
