mod alerts;
mod app;
mod apps;
mod charts;
mod config;
mod gpu;
mod history;
mod palette;
mod panel;
mod popup;
mod power;
mod sensors;
mod settings;
mod sys;
mod ui;

fn main() -> cosmic::iced::Result {
    if std::env::args().any(|a| a == "--bench") {
        let mut s = sensors::Sampler::new();
        for procs in [false, true] {
            let t = std::time::Instant::now();
            for _ in 0..20 {
                let _ = s.sample(procs, None);
            }
            println!("sample(procs={procs}): {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--dump") {
        // Print a sample taken one second after the first (rates need a delta) and exit.
        let mut s = sensors::Sampler::new();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let snap = s.sample(true, None);
        let mut procs = snap.procs.clone();
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        println!("{:#?}", sensors::Snapshot { procs: procs.into_iter().take(5).collect(), ..snap });
        return Ok(());
    }
    if std::env::var_os("BETTERMON_SHOTS").is_some() {
        // Transparent and undecorated so the captures cut out cleanly.
        let settings = cosmic::app::Settings::default()
            .size(cosmic::iced::Size::new(620.0, 1300.0))
            .transparent(true)
            .client_decorations(false);
        return cosmic::app::run::<app::App>(settings, ());
    }
    if std::env::var_os("BETTERMON_GALLERY").is_some() {
        let settings = cosmic::app::Settings::default().size(cosmic::iced::Size::new(500.0, 1200.0));
        return cosmic::app::run::<app::App>(settings, ());
    }
    cosmic::applet::run::<app::App>(())
}

#[cfg(test)]
mod fixture_tests;
