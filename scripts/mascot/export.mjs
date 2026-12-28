// Takes the mascot's drawing out of its prototype (`prototype.html`), as the
// shell reads it: crates/norbanner-mascot/art/mascot.bin.
//
//   node scripts/mascot/export.mjs [folder]
//
// With a folder, it also records there every pose of the prototype, for
// `MASCOT_RECORD=<folder> cargo test -p norbanner-mascot -- --ignored` to
// compare. Needs Chrome (CHROME: where it is).
import {spawn} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, '../../crates/norbanner-mascot/art/mascot.bin');
const record = process.argv[2];
const chrome = process.env.CHROME ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const PORT = 9801;
const wait = ms => new Promise(r => setTimeout(r, ms));

// What the page is asked: its layers, what a pose draws, its numbers, and
// how she moves. It stands still otherwise.
const hook = String.raw`
window.LAYERS=()=>{const o={};for(const k in L)o[k]={fx:L[k].fx||0,items:L[k].map(i=>({...i,clip:i.clip||null}))};return JSON.stringify(o)};
window.REC=(fn)=>{const ops=[],st=[];let m=[1,0,0,1,0,0],a=1,fs='',ss='',lw=1,dash=[],path=[],nc=0;const R=v=>Math.round(v*1e3)/1e3;
 const mul=(b)=>{const c=m;m=[c[0]*b[0]+c[2]*b[1],c[1]*b[0]+c[3]*b[1],c[0]*b[2]+c[2]*b[3],c[1]*b[2]+c[3]*b[3],c[0]*b[4]+c[2]*b[5]+c[4],c[1]*b[4]+c[3]*b[5]+c[5]]};
 const pt=(x,y)=>[R(m[0]*x+m[2]*y+m[4]),R(m[1]*x+m[3]*y+m[5])];
 const s=()=>R(Math.sqrt(Math.abs(m[0]*m[3]-m[1]*m[2])));
 const name=c=>typeof c=='string'?c:(c.tag||'grad');
 const G={canvas:{},save(){st.push([m,a,fs,ss,lw,dash,nc])},restore(){let n;[m,a,fs,ss,lw,dash,n]=st.pop();while(nc>n){ops.push(['pop']);nc--}},translate(x,y){mul([1,0,0,1,x,y])},scale(x,y){mul([x,0,0,y,0,0])},rotate(r){mul([Math.cos(r),Math.sin(r),-Math.sin(r),Math.cos(r),0,0])},
 beginPath(){path=[]},moveTo(x,y){path.push('M',...pt(x,y))},lineTo(x,y){path.push('L',...pt(x,y))},quadraticCurveTo(a,b,c,d){path.push('Q',...pt(a,b),...pt(c,d))},bezierCurveTo(a,b,c,d,e,f){path.push('C',...pt(a,b),...pt(c,d),...pt(e,f))},closePath(){path.push('Z')},
 rect(x,y,w,h){path.push('M',...pt(x,y),'L',...pt(x+w,y),'L',...pt(x+w,y+h),'L',...pt(x,y+h),'Z')},
 fill(r){ops.push(['fill',name(fs),R(a),r=='evenodd'?1:0,path.slice()])},stroke(){ops.push(['stroke',ss,R(a),R(lw*s()),path.slice()])},clip(r){ops.push(['clip',r=='evenodd'?1:0,path.slice()]);nc++},
 createRadialGradient(x,y,z,p,q,r){const g={stops:[],r,addColorStop(o,c){g.stops.push([o,c])},get tag(){return 'rad '+g.stops.map(s=>s.join(' ')).join('|')}};return g},createLinearGradient(x0,y0,x1,y1){const g={stops:[],addColorStop(o,c){g.stops.push([o,c])},get tag(){return 'lin '+y0+' '+y1}};return g},
 fillRect(x,y,w,h){ops.push(['glow',name(fs),R(a),pt(x,y).concat(pt(x+w,y+h))])},setLineDash(d){dash=d},
 set globalAlpha(v){a=v},get globalAlpha(){return a},set fillStyle(v){fs=v},set strokeStyle(v){ss=v},set lineWidth(v){lw=v},set lineJoin(v){},set lineCap(v){}};
 const old=g;g=G;fn();g=old;return ops};
window.POSES=GROUPS.map(([t,l])=>[t,l.map(p=>p.n)]);
window.SHOT=(n,t,ropa,sticker,pk)=>{const p=P(n),v={...BASE,...p.v,...(p.o.a?p.o.a(t):{})};if(pk)Object.assign(v,pk);const o={...p.o,...(p.o.ex?.(t)||{}),ropa,sticker:sticker?1:undefined};return REC(()=>{character(v,o,t);if(p.o.cloud)at(330+v.hx+sin(t)*8,130,0,1.4,()=>show('nube'));effects(o,t,v)})};
window.NUMS=(n,t)=>{const p=P(n);return{...BASE,...p.v,...(p.o.a?p.o.a(t):{})}};
window.LIFE=(plan)=>{Math.random=()=>.5;const out=[];for(const[name,secs]of plan){fixed=P(name);for(let i=0;i<secs*120;i++){step(1/120);if(i%6==0)REC(()=>character(V,opt(cur0,{eyes:face.eyes,mouth:face.mouth,...(cur0.o.ex&&!faceNext?cur0.o.ex(T-t0):{})}),T));if(i%60==59){const q={pose:cur0.n,T,eyes:face.eyes,mouth:face.mouth};for(const k in BASE)q[k]=V[k];q.ph=V.ph;out.push(q)}}}return out};
`;
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'mascot-'));
let html = fs.readFileSync(path.join(here, 'prototype.html'), 'utf8');
const mark = 'let n=0,ms=0,since=0;';
if (!html.includes(mark)) throw new Error('the prototype changed: no place for the hook');
html = html.replace(mark, () => hook + mark).replace('}else requestAnimationFrame(loop);', '}');
fs.writeFileSync(path.join(work, 'index.html'), html);

const browser = spawn(chrome, ['--headless=new', '--mute-audio', '--remote-debugging-port=' + PORT,
  '--user-data-dir=' + path.join(work, 'profile'), '--window-size=1300,900',
  pathToFileURL(path.join(work, 'index.html')).href], {stdio: 'ignore'});
let page;
for (let i = 0; i < 40 && !page; i++) {
  await wait(300);
  try {
    const all = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
    page = all.find(x => x.type === 'page');
  } catch {}
}
if (!page) throw new Error('Chrome did not open the page');
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise(r => { socket.onopen = r; });
let id = 0;
const waiting = {};
socket.onmessage = m => {
  m = JSON.parse(m.data);
  if (m.id) waiting[m.id]?.(m.result);
};
const call = (method, params = {}) => new Promise(r => {
  waiting[++id] = r;
  socket.send(JSON.stringify({id, method, params}));
});
const ask = async expression => {
  const r = await call('Runtime.evaluate', {expression, returnByValue: true});
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
  return r.result?.value;
};
await wait(3000);
const L = JSON.parse(await ask('LAYERS()'));
if (record) {
  fs.mkdirSync(record, {recursive: true});
  const names = (await ask('POSES')).flatMap(x => x[1]);
  const times = JSON.stringify([0, .4, .9, 1.3, 1.9, 2.6, 3.1, 4.7, 6.2, 7.3, 9.9]);
  const shots = [];
  for (const name of names) {
    const n = JSON.stringify(name);
    shots.push(await ask(`JSON.stringify(${times}.map((t,i)=>({n:${n},t,ropa:i%2,sticker:i%3?0:1,` +
      `num:NUMS(${n},t),ops:SHOT(${n},t,i%2,i%3?0:1)})))`));
  }
  fs.writeFileSync(path.join(record, 'shots.jsonl'), shots.join('\n'));
  const plan = names.map(n => [n, 2]);
  const frames = await ask(`LIFE(${JSON.stringify(plan)})`);
  fs.writeFileSync(path.join(record, 'life.json'), JSON.stringify({plan, frames}));
}
const closed = new Promise(r => browser.on('exit', r));
call('Browser.close');
await Promise.race([closed, wait(5000)]);

// Packed: each piece's cut, clips and items; points in 1/32 of a unit.
const P=d=>{const k=d.match(/[MLCQZ]|-?\d*\.?\d+/g),o=[],N={M:1,L:1,C:3,Q:2};let i=0;while(i<k.length){const c=k[i++];if(c=='Z'){o.push(['Z']);continue}const a=[c];for(let n=0;n<N[c]*2;n++)a.push(+k[i++]);o.push(a)}return o};
const LINE='#261a23',plain=(p,c)=>({p,c,o:1,clip:null});
L.sombra={fx:0,items:[{glow:[0,0],rx:100,ry:100,o:1,shadow:1,clip:null}]};
L.sisa_mask={fx:0,items:[plain(P('M299 380C290 392 286.5 405 286.5 418C286.5 429 291 437 301 443L345 443L345 380Z'),'#ffffff')]};
const bite=(x0,x1,y,first,step,n,dip,low)=>{let d=`M${x0} ${low}L${x0} ${y}`;for(let i=0;i<n;i++)d+=`Q${first+i*step} ${y+dip} ${first+step/2+i*step} ${y+(i%2?1:-2)}`;return P(d+`L${x1} ${low}Z`)};
for(const c of[1,2]){L['archivo_'+c]={...L.archivo,cut:bite(286,374,396+27*c,297,22,4,13,500)};L['carpeta_'+c]={...L.carpeta,cut:bite(240,420,420+35*c,255,30,6,17,560)}}
const tri=P('M-10 -8L10 -5L4 10Z');
[['a','#ffffff'],['b','#4d9be0'],['c','#f2bd4b'],['d','#ffe09a']].forEach(([n,c])=>L['miga_'+n]={fx:0,items:[{p:tri,s:LINE,w:5.1,clip:null},plain(tri,c)]});
const b=[],u8=v=>b.push(v&255),u16=v=>{u8(v);u8(v>>8)},i16=v=>{if(v<-32768||v>32767)throw v;u16(v&65535)},f32=v=>{const x=Buffer.alloc(4);x.writeFloatLE(v);b.push(...x)};
const put=p=>{u16(p.length);for(const a of p)u8('MLQCZ'.indexOf(a[0]));for(const a of p)for(let i=1;i<a.length;i++)i16(Math.round(a[i]*32))};
const G={gh:1,gr:2,gi:3,gt:4};
const col=c=>{if(G[c])return[G[c],0,0,0];let m=/^rgb\((\d+),(\d+),(\d+)\)$/.exec(c)||/^(\d+),(\d+),(\d+)$/.exec(c);if(m)return[0,+m[1],+m[2],+m[3]];c=c.slice(1);if(c.length==3)c=[...c].map(x=>x+x).join('');if(!/^[0-9a-f]{6}$/i.test(c))throw c;return[0,...[0,2,4].map(i=>parseInt(c.slice(i,i+2),16))]};
u16(Object.keys(L).length);
for(const[n,l]of Object.entries(L)){u8(n.length);b.push(...Buffer.from(n));u8(l.fx);u8(l.cut?1:0);if(l.cut)put(l.cut);
 const clips=[],key=[];for(const i of l.items)if(i.clip){const k=JSON.stringify(i.clip);if(!key.includes(k)){key.push(k);clips.push(i.clip)}}
 u8(clips.length);clips.forEach(put);u16(l.items.length);
 for(const i of l.items){u8(i.glow?3:i.s?2:i.eo?1:0);u8(i.clip?key.indexOf(JSON.stringify(i.clip))+1:0);f32(i.o??1);
  if(i.glow){(i.shadow?[6,0,0,0]:i.col?col(i.col):[5,0,0,0]).forEach(u8);i.glow.forEach(f32);f32(i.rx);f32(i.ry)}
  else{col(i.s||i.c).forEach(u8);if(i.s){f32(+i.w);const d=i.dash||[];u8(d.length);d.forEach(f32)}put(i.p)}}}
fs.writeFileSync(out, Buffer.from(b));
console.log(Object.keys(L).length, 'pieces,', b.length, 'bytes');
try {
  fs.rmSync(work, {recursive: true, force: true, maxRetries: 5});
} catch {}
process.exit();
