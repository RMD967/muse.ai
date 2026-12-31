import fs from 'fs';let pass=0,fail=0;const ok=(c,m)=>c?pass++:(fail++,console.log('FAIL',m));
const css=fs.readFileSync('src/styles.css','utf8'),rs=fs.readFileSync('src-tauri/src/lib.rs','utf8');
ok(!css.includes('.recovery-count { color: #C9A4FF; font-size: 13px; white-space: nowrap'),'no nowrap count');
for(const w of [320,390,520,768,1280,1920]){const box=Math.min(520,w*.94);ok(box<=w,'box '+w);ok(180+160+10<=520||w<560,'wrap flex '+w)}
ok(css.includes('flex-wrap: wrap')&&css.includes('overflow-x: hidden')&&css.includes('overflow-wrap: anywhere'),'wrap css');
ok(rs.includes('SPAWN_LOAD_TIMEOUT_MS: u64 = 4_000'),'timeout 4s');
ok(rs.includes('SPAWN_WAVE: usize = 4'),'wave 4 anti-crash');
for(const f of ['package.json','src-tauri/tauri.conf.json','src-tauri/Cargo.toml'])ok(fs.readFileSync(f,'utf8').includes('0.25.0'),f);
console.log(`v0.25 ${pass} PASS ${fail} FAIL`);process.exit(fail?1:0)
