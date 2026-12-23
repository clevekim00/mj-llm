use mj_llm_muse::Muse;
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let muse = Muse::local(8000)?;
    match args.as_slice() {
        [cmd] if cmd == "models" => {
            for id in muse.models()? {
                println!("{id}")
            }
        }
        [cmd, id] if cmd == "chat" => println!(
            "{}",
            muse.chat(id, &std::io::read_to_string(std::io::stdin())?)?
        ),
        _ => return Err("usage: mj-llm-muse models | chat MODEL < prompt.txt".into()),
    }
    Ok(())
}
