mod store;
mod bench;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn pair(detail: bool) -> linux::Sample { let mut s = linux::Sampler::new(); s.sample(detail); std::thread::sleep(std::time::Duration::from_millis(250)); s.sample(detail) }
mod audit;
mod network;
mod process;
mod energy;
mod linux;
fn main() {println!("{}",serde_json::to_string(&linux::Sampler::new().sample(true)).unwrap());}
