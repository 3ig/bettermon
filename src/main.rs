mod app;
mod charts;
mod config;
mod history;
mod sensors;

fn main() -> cosmic::iced::Result {
    if std::env::args().any(|a| a == "--dump") {
        // Print two samples one second apart (rates need a delta) and exit.
        let mut s = sensors::Sampler::new();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let snap = s.sample(true);
        let mut procs = snap.procs.clone();
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        println!("{:#?}", sensors::Snapshot { procs: procs.into_iter().take(5).collect(), ..snap });
        return Ok(());
    }
    cosmic::applet::run::<app::App>(())
}
