mod audit;
mod network;
mod process;
mod energy;
mod linux;
fn main() {println!("{}",serde_json::to_string(&linux::Sampler::new().sample(true)).unwrap());}
