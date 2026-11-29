mod recording;

use anyhow::{bail, Context, Result};
use redge_core::{metrics, read_events, read_pcap, write_events, Demo, Project};
use redge_renode::{Message, Session};
use std::{env, fs, sync::mpsc, thread};
fn main() -> Result<()> {
    let a: Vec<_> = env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).map(String::as_str).context("missing argument");
    match a.first().map(String::as_str){
    Some("new")=>Project::demo().save(arg(1)?)?,
    Some("validate")=>{let p=Project::load(arg(1)?)?;println!("{}: {} nodes",p.name,p.nodes.len());},
    Some("export")=>fs::write(arg(2)?,Project::load(arg(1)?)?.script()?)?,
    Some("demo")=>{
        let p=Project::load(arg(1)?)?;
        let steps:usize=arg(2)?.parse()?;
        let mut d=Demo::new(p.seed);
        let mut events=vec![];
        for _ in 0..steps{
            events.extend(d.step(&p));
        }
        write_events(arg(3)?,&events)?;
        eprintln!("Synthetic preview, not Renode data");
    }
    ,
    Some("metrics")=>println!("{}",serde_json::to_string_pretty(&metrics(&read_events(arg(1)?)?))?),
    Some("pcap")=>println!("{}",serde_json::to_string_pretty(&read_pcap(arg(1)?)?)?),
    Some("run")=>{
        let p=Project::load(arg(1)?)?;
        let seconds:f64=arg(2)?.parse()?;
        if !(seconds.is_finite()&&seconds>0.){
            bail!("invalid duration")
        }
        ;
        let port:u16=arg(3)?.parse()?;
        let exe=a.get(4).map(String::as_str).unwrap_or("renode");
        let (tx,rx)=mpsc::channel();
        thread::spawn(move||while let Ok(m)=rx.recv(){
            if let Message::Log(s)=m{
                eprintln!("{s}")
            }
        }
        );
        let mut s=Session::launch(exe,port,tx)?;
        let mut c=p.commands()?;
        c.push(format!("emulation RunFor \"{seconds:.9}\""));
        for r in s.batch(&c)?{
            println!("{r}");
        }
    }
    ,
    Some("sweep")=>{
        let mut p=Project::load(arg(1)?)?;
        let dir=arg(2)?;
        fs::create_dir_all(dir)?;
        for seed in a.iter().skip(3){
            p.seed=seed.parse()?;
            let path=format!("{dir}/seed-{}.redge",p.seed);
            p.save(&path)?;
            fs::write(format!("{dir}/seed-{}.resc",p.seed),p.script()?)?;
            println!("{path}");
        }
    }
    ,
    Some("record") => {
        let project = Project::load(arg(1)?)?;
        recording::record(&project, arg(2)?.parse()?, std::path::Path::new(arg(3)?))?;
    }
    Some("sweep-run") => {
        let mut project = Project::load(arg(1)?)?;
        let seconds = arg(2)?.parse()?;
        let directory = std::path::Path::new(arg(3)?);
        let seeds: Vec<u32> = a.iter().skip(4).map(|seed| seed.parse()).collect::<std::result::Result<_, _>>()?;
        anyhow::ensure!(!seeds.is_empty(), "provide at least one seed");
        let distinct: std::collections::HashSet<_> = seeds.iter().collect();
        anyhow::ensure!(distinct.len() == seeds.len(), "seeds must be unique");
        fs::create_dir_all(directory)?;
        for seed in seeds {
            project.seed = seed;
            recording::record(&project, seconds, &directory.join(format!("seed-{seed}")))?;
        }
    }
    _=>println!("Redge CLI\nnew FILE\nvalidate FILE\nexport FILE SCRIPT\ndemo FILE STEPS EVENTS.jsonl\nmetrics EVENTS.jsonl\npcap CAPTURE.pcap\nrun FILE SECONDS PORT [RENODE_EXE]\nsweep FILE OUT_DIR SEED [SEED ...]\nrecord FILE SECONDS NEW_OUT_DIR\nsweep-run FILE SECONDS OUT_DIR SEED [SEED ...]"),
}
    Ok(())
}
