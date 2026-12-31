// Modelo tiempos arranque 29 contenedores, carga tipica 2.5s, peor 6s timeout
const N=29, load=2500, worst=6000;
const beforeTypical=N*(load+350), beforeWorst=N*(worst+350);
const waves=Math.ceil(N/4);
const afterTypical=waves*(load+4*120), afterWorst=waves*(worst+4*120);
console.log(JSON.stringify({N,waves,beforeTypicalMs:beforeTypical,afterTypicalMs:afterTypical,beforeWorstMs:beforeWorst,afterWorstMs:afterWorst,speedupTypical:+(beforeTypical/afterTypical).toFixed(2)},null,2));
if(!(afterTypical<beforeTypical/2.5)) process.exit(1);
