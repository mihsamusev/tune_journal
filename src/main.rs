use anyhow::Result;

fn greeting() -> &'static str {
    "tune_journal"
}

fn main() -> Result<()> {
    println!("{}", greeting());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greeting_names_the_app() {
        assert_eq!(greeting(), "tune_journal");
    }
}
