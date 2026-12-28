// Evalúa un archivo JS (cuerpo de función async) en el Obsidian de reference.sh y opcionalmente captura.
// Uso: node tools/parity/cdp.mjs consulta.js [captura.png]   T=<id> elige otra ventana, PARITY_PORT otro puerto.
import fs from 'fs';
const t=(await (await fetch(`http://127.0.0.1:${process.env.PARITY_PORT||9333}/json/list`)).json()).find(x=>x.type==='page'&&(process.env.T?x.id===process.env.T:x.url.startsWith('app://obsidian.md/index.html')));
const ws=new WebSocket(t.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
let id=0;const p=new Map();ws.onmessage=m=>{const d=JSON.parse(m.data);if(p.has(d.id)){p.get(d.id)(d);p.delete(d.id)}};
const send=(method,params={})=>new Promise(r=>{p.set(++id,r);ws.send(JSON.stringify({id,method,params}))});
const r=await send('Runtime.evaluate',{expression:`(async()=>{${fs.readFileSync(process.argv[2],'utf8')}})()`,awaitPromise:true,returnByValue:true});
console.log(r.result.exceptionDetails?JSON.stringify(r.result.exceptionDetails.exception):JSON.stringify(r.result.result.value,null,1));
if(process.argv[3]){const s=await send('Page.captureScreenshot',{format:'png'});fs.writeFileSync(process.argv[3],Buffer.from(s.result.data,'base64'))}
process.exit(0);
