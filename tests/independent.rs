
use solana_fee_wire_vectors::*;
#[test] fn python_oracle(){
 let (mut f_n,mut d)=(0,0);
 for l in include_str!("vectors.tsv").lines(){let f:Vec<_>=l.split('\t').collect();
  if f[0]=="F"{let g=|i:usize|f[i].parse::<u64>().unwrap();
   match transaction_fee(g(1),g(2),g(3)){Ok(x)=>assert_eq!(format!("{},{},{},{},{}",x.base_lamports,x.burned_lamports,x.prioritization_lamports,x.validator_lamports,x.total_lamports),f[4],"{l}"),
    Err(_)=>assert_eq!(f[4],"ERR","{l}")} f_n+=1;}
  else {assert_eq!(default_cu_limit(f[1].parse().unwrap(),f[2].parse().unwrap()).to_string(),f[3]);d+=1;}}
 assert_eq!((f_n,d),(2000,500));}
// independent canonical encoder: bit groups, not the crate loop
fn canon(v:u16)->Vec<u8>{let g=[v&127,(v>>7)&127,(v>>14)&3];
 if v<128{vec![g[0] as u8]}else if v<16384{vec![g[0] as u8|128,g[1] as u8]}
 else{vec![g[0] as u8|128,g[1] as u8|128,g[2] as u8]}}
#[test] fn exhaustive_wire(){
 for v in 0..=u16::MAX{assert_eq!(encode_compact_u16(v),canon(v));}
 // every 1..=3 byte string: accepted iff it is exactly canon(value) as a prefix-free whole
 let mut acc=0u64; let set:std::collections::HashSet<Vec<u8>>=(0..=u16::MAX).map(canon).collect();
 for n in 1..=3usize{for x in 0..(1u32<<(8*n)){let b:Vec<u8>=(0..n).map(|i|(x>>(8*i)) as u8).collect();
  match decode_compact_u16(&b){Ok((v,used))=>{assert_eq!(canon(v),b[..used],"{b:02x?}");
     // if extra bytes present they are stream remainder, used must be canonical length
     assert!(used<=n);acc+=1;}
   Err(_)=>{ // no canonical encoding is a prefix that should have been accepted
     assert!(!(1..=n).any(|k|set.contains(&b[..k].to_vec())),"{b:02x?}");}}}}
 println!("accepted strings (incl stream remainders) {acc}");}
#[test] fn fee_properties(){
 for p in [0,1,999,1_000_000,u64::MAX/2]{for l in [0,1,199_999,200_000,1_400_000,1_400_001,u32::MAX as u64]{
  if let Ok(f)=transaction_fee(2,p,l){assert_eq!(f.burned_lamports+f.validator_lamports,f.total_lamports);
   assert_eq!(f.total_lamports-f.base_lamports,f.prioritization_lamports);}}}
 assert_eq!(prioritization_fee(7,1_400_001),prioritization_fee(7,1_400_000));}
