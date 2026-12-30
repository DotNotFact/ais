use studio_market::{checks::review_plan, load_catalog, load_catalog_file};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let id = args
        .next()
        .ok_or("Укажите id комплекта и при необходимости файл каталога.")?;
    let catalog = if let Some(path) = args.next() {
        load_catalog_file(std::path::Path::new(&path))?
    } else {
        load_catalog(include_str!("../data/catalog.json"))?
    };
    if args.next().is_some() {
        return Err("Лишний аргумент. Укажите только id и путь к каталогу.".into());
    }
    let report = review_plan(&catalog, &id)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.steps.iter().any(|step| !step.blockers.is_empty()) {
        std::process::exit(2);
    }
    Ok(())
}
