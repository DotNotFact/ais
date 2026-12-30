use studio_market::{
    HardwareProfile, Verdict,
    goals::{cards, goals},
    load_catalog,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = load_catalog(include_str!("../data/catalog.json"))?;
    let goals = goals()?;
    let profile = HardwareProfile::new("windows-x64", false);
    for card in cards(&goals, &catalog, &profile) {
        println!("{}", card.name);
        if card.candidates.is_empty() {
            println!("  Нет привязанного комплекта");
        }
        for c in card.candidates {
            println!(
                "  {} · неполные метаданные у {} компонентов",
                c.id,
                c.incomplete.len()
            );
            match c.hardware {
                Some(v) => {
                    let (status, messages) = match v.verdict {
                        Verdict::Compatible { notes, .. } => {
                            ("По известным требованиям подходит", notes)
                        }
                        Verdict::Rejected { reasons, .. } => ("Недоступно", reasons),
                        Verdict::Unknown { unverified, .. } => ("Нужна проверка", unverified),
                    };
                    println!("    {status}");
                    for reason in messages {
                        println!("      {reason}");
                    }
                }
                None => println!("    Нет записи в каталоге"),
            }
        }
    }
    Ok(())
}
