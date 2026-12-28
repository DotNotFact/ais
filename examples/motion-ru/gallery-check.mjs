// Offline comparison of the actual painter. No providers, assets or queue writes.
import {prepare} from "./film.mjs";
import {mkdtempSync,readFileSync,writeFileSync,rmSync} from "node:fs";
import {execFileSync} from "node:child_process";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {pathToFileURL} from "node:url";
const fixture={product:"Ваша библиотека",labels:["Книги","Главы","Пауза","Темп","Поиск","Звук"],cta:"Слушать"};
const variants=[];
for(const id of AISStage.ids){
 const staging={...AISStage.score(),prompt:id};
 const props=await prepare({topic:"Чтение",brief:"+recipe\n"+JSON.stringify({...fixture,staging})});
 variants.push({id,...props});
}
function compare(variants){
 const sheet=document.createElement("canvas"),ctx=sheet.getContext("2d");
 sheet.width=1512;sheet.height=1040;
 ctx.fillStyle="#10131b";ctx.fillRect(0,0,sheet.width,sheet.height);
 function type(text,x,y,font,color="#f7f8ff"){
  ctx.font=font+"px Segoe UI";ctx.fillStyle=color;ctx.fillText(text,x,y)
 }
 type("AIS    /    Карточки",36,54,"600 32");
 const frames=[443,462,477],samples=[],results=[],edges=[];
 const gap=(a,b)=>a.reduce((n,v,i)=>n+Math.abs(v-b[i]),0)/(a.length*.75);
 for(const [j,{id,board,direction,client}] of variants.entries()){
  const info=AISStage.describe(id);
  const el=document.createElement("canvas");
  const painter=createFilmPainter(el,board,direction,960,false,client);
  const small=document.createElement("canvas");small.width=160;small.height=90;
  const g=small.getContext("2d",{willReadFrequently:true});
  function frame(n){
   painter.draw(n);g.drawImage(el,0,0,160,90);return g.getImageData(0,0,160,90).data
  }
  const {start,end}=direction.scenes.find(s=>s.id==="prompt");
  const cuts=[start-1,start,end-1,end].map(frame);
  const jumps=[gap(cuts[0],cuts[1]),gap(cuts[2],cuts[3])];
  if(jumps.some(x=>x>52))throw Error("cut "+id+" "+jumps);
  const delta=j?cuts.map((pixels,i)=>gap(pixels,edges[i])):[];
  if(delta.some(d=>d!==0))throw Error("changed boundary "+id+" "+delta);
  if(!j)edges.push(...cuts);
  const y=122+j*308;
  type(info.name+"   /   "+id,36,y,"600 24");
  type(info.phrase,488,y,"21","#b0bdd2");
  const poses=frames.map((n,i)=>{
   const px=frame(n),x=36+i*486;
   ctx.drawImage(el,x,y+14,468,263);
   ctx.fillStyle="#10131bd9";ctx.fillRect(x+395,y+20,66,30);
   type(String(n),x+413,y+41,"600 18","#fff");
   return px
  });
  for(const [i,n] of frames.entries())if(gap(poses[i],frame(n))!==0)throw Error("nonrepeatable "+id+" "+n);
  const distances=samples.map(p=>gap(p,poses[1]));
  if(distances.some(v=>v<5))throw Error("indistinct "+id);
  samples.push(poses[1]);results.push({id,jumps,distances,delta});
 }
 return {results,image:sheet.toDataURL("image/png").split(",")[1]};
}
const tmp=mkdtempSync(join(tmpdir(),"ais-gallery-"));
try{
 const path=join(tmp,"index.html");
 const src=["geometry.js","staging.js","scenes.js"].map(p=>readFileSync(new URL(p,import.meta.url),"utf8")).join("\n");
 writeFileSync(path,"<pre></pre><script>"+src+"\ntry{document.querySelector('pre').textContent=JSON.stringify(("+
  compare.toString()+")("+JSON.stringify(variants).replaceAll("<","\\u003c")+"))}catch(e){document.querySelector('pre').textContent=JSON.stringify({error:e.message})}</script>");
 const chrome=process.env.AIS_CHROME||join(process.env.ProgramFiles,"Google/Chrome/Application/chrome.exe");
 const dom=execFileSync(chrome,["--headless","--disable-background-networking","--disable-sync","--no-first-run",
  "--user-data-dir="+join(tmp,"profile"),"--dump-dom",pathToFileURL(path).href],{windowsHide:true,encoding:"utf8",maxBuffer:16000000,timeout:60000,stdio:["ignore","pipe","pipe"]});
 const report=JSON.parse(dom.match(/<pre>(.*?)<\/pre>/s)[1]);
 if(report.error)throw Error(report.error);
 console.log(report.results);
 if(process.argv[2])writeFileSync(process.argv[2],Buffer.from(report.image,"base64"),{flag:"wx"});
}finally{rmSync(tmp,{recursive:true,force:true,maxRetries:4})}
