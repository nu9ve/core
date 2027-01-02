//! What a real repo says: `cargo run -p nu9ve-updates --example releases -- owner repo product`.

use nu9ve_updates::{Answer, GitHubFeed, Machine};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [owner, repo, product] = args.as_slice() else {
        eprintln!("releases <owner> <repo> <product>");
        std::process::exit(2);
    };
    let windows = Machine {
        platform: "windows".into(),
        arch: "x64".into(),
        system: "10.0.26100".into(),
    };
    let mut failed = false;
    for machine in [Machine::current(), windows] {
        let answer = GitHubFeed::new(owner, repo, product, machine.clone()).fetch();
        println!("{machine:?}: {answer:?}");
        failed |= answer == Answer::Failed;
    }
    std::process::exit(i32::from(failed));
}
