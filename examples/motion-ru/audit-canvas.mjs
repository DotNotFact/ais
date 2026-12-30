// Isolated Chromium layout test, no video output or providers.
import {prepare,compile} from "./film.mjs";
import {geometryErrors} from "./release.mjs";
import {inspect,samples} from "./inspect-actions.mjs";
import {treeProbe,crossings} from "./tree-audit.mjs";
import {mkdtempSync,readFileSync,writeFileSync,rmSync} from "node:fs";
import {execFileSync} from "node:child_process";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {pathToFileURL} from "node:url";
const mode=process.argv[2],demo=["--recipe","--direct","--result"].includes(mode);
const fixture={product:"От идеи до премьеры",labels:["Кадры","Текст","Цвет","Звук","Голос","Рендер"],cta:"Создать ролик"};
const brief=mode==="--recipe"?"+recipe\n"+JSON.stringify(fixture):[fixture.product,fixture.labels.join("|"),fixture.cta].join("\n");
const saved=mode==="--result"?JSON.parse(readFileSync(process.argv[5],"utf8")):null;
const model=saved?.recipe??saved;
const props=await prepare(mode==="--result"?{topic:"Демо",brief:"+recipe\n"+JSON.stringify(model)}:demo?{topic:"Кино",brief}:{topic:"AIS",brief:mode?"+ais-local"+(process.env.AIS_LOCAL_STAGING?"\n"+process.env.AIS_LOCAL_STAGING:""):"+ais"});
if(mode&&!demo)Object.assign(props,compile({...props.client,bass:JSON.parse(readFileSync(mode,"utf8")).bass}));
const folder=mkdtempSync(join(tmpdir(),"ais-canvas-"));
try{
 const html=join(folder,"test.html");
 const src=["geometry.js","staging.js","scenes.js"].map(p=>readFileSync(new URL(p,import.meta.url),"utf8")).join("\n");
 writeFileSync(html,`<!doctype html><meta charset="utf-8"><canvas></canvas><pre></pre><script>
 ${src}
 const {board,direction,client}=${JSON.stringify(props).replaceAll("<","\\u003c")};
 const output=document.querySelector("pre");
 try{
 const painter=createFilmPainter(document.querySelector("canvas"),board,direction,1920,false,client);
 const results={},rows=[],opening=[];
 let branches=[],treePixels;
 const readTree=()=>{
  const canvas=document.querySelector("canvas");
  return canvas.getContext("2d").getImageData(0,0,canvas.width,canvas.height).data
 };
 const samples=${JSON.stringify(samples)},points=samples.map(i=>board.outputFrame?.[i]??i);
 const bytes=samples.length*640*360*3,rgb=new Uint8Array(bytes);
 const probe=document.createElement("canvas");probe.width=640;probe.height=360;
 const pc=probe.getContext("2d",{willReadFrequently:true});pc.imageSmoothingQuality="high";
 const mini=document.createElement("canvas");mini.width=128;mini.height=72;
 const ctx=mini.getContext("2d",{willReadFrequently:true});
 ctx.imageSmoothingQuality="high";
 for(let f=0;f<board.frames;f++){
  const capture=f===799?(${treeProbe.toString()})(document.querySelector("canvas").getContext("2d")):null;
  const r=painter.inspect(f);
  if(capture){branches=capture();treePixels=readTree()}
  const idx=points.indexOf(f);
  if(idx>=0){
   pc.drawImage(document.querySelector("canvas"),0,0,640,360);
   const px=pc.getImageData(0,0,640,360).data;
   for(let j=0,k=idx*640*360*3;j<px.length;j+=4){rgb[k++]=px[j];rgb[k++]=px[j+1];rgb[k++]=px[j+2]}
  }
  if(f<${process.argv[4]==="--full"?props.board.frames:props.direction.scenes[1].end}&&${Boolean(process.argv[3])}){
   ctx.drawImage(document.querySelector("canvas"),0,0,128,72);
   const px=ctx.getImageData(0,0,128,72).data;
   let gray="";
   for(let j=0;j<px.length;j+=4)gray+=String.fromCharCode(Math.round(.2126*px[j]+.7152*px[j+1]+.0722*px[j+2]));
   opening.push(btoa(gray))
  }
  rows.push(r);
  const x=results[r.scene]??={frames:0,labels:0,failures:0,first:{}};
  x.frames++;x.labels+=r.labels.length;
  if(r.issues.length)x.failures++;
  for(const a of r.issues)x.first[a.kind]??={f,text:a.text};
 }
 const invalid=(${geometryErrors.toString()})(rows,{project:direction.project,pages:direction.scenes});
 const actions=(${inspect.toString()})(rgb,client.reference?"reference":"campaign");
 // 80 arm segments + trunk + 4 fork joints + 15 limbs + 30 shoots.
 if(branches.length!==130)invalid.push("tree/skeleton/"+branches.length);
 const collisions=(${crossings.toString()})(branches);
 for(const pair of collisions)invalid.push("tree/crossing/"+pair.join("/"));
 results.tree.segments=branches.length;
 results.tree.crossings=collisions.length;
 // Revisit after a different scene and an earlier tree pose, without resetting caches.
 painter.inspect(713);
 const finishProbe=(${treeProbe.toString()})(document.querySelector("canvas").getContext("2d"));
 painter.inspect(799);
 const replayPaths=finishProbe();
 results.tree.repeatPaths=JSON.stringify(branches)===JSON.stringify(replayPaths);
 const replay=readTree();
 if(!results.tree.repeatPaths)invalid.push("tree/paths/799");
 results.tree.seekExact=replay.length===treePixels.length&&replay.every((v,i)=>v===treePixels[i]);
 if(!results.tree.seekExact){
  let count=0,x0=1920,x1=0,y0=1080,y1=0;
  replay.forEach((v,i)=>{
   if(v===treePixels[i])return;
   const x=(i>>2)%1920,y=Math.floor(i/7680);
   count++;x0=Math.min(x0,x);x1=Math.max(x1,x);y0=Math.min(y0,y);y1=Math.max(y1,y)
  });
  results.tree.delta=[count,x0,y0,x1,y1];
  const first=replay.findIndex((v,i)=>v!==treePixels[i]);
  invalid.push("tree/seek/799/"+first+"/"+treePixels[first]+"/"+replay[first])
 }
 for(const id of actions.missing)invalid.push("action/"+id+"/"+actions.signals[id]);
 output.textContent=JSON.stringify(invalid.length?{...results,error:invalid.slice(0,10)}:results);
 if(opening.length)document.body.appendChild(document.createElement("code")).textContent=opening.join("");
 }catch(e){output.textContent=JSON.stringify({error:e.message})}
 </script>`);
 const chrome=process.env.AIS_CHROME||join(process.env.ProgramFiles,"Google/Chrome/Application/chrome.exe");
 const dom=execFileSync(chrome,["--headless","--disable-background-networking","--disable-sync","--no-first-run",
  "--user-data-dir="+join(folder,"profile"),"--dump-dom",pathToFileURL(html).href],{windowsHide:true,encoding:"utf8",maxBuffer:16000000,timeout:120000,stdio:["ignore","pipe","pipe"]});
 if(process.argv[3])writeFileSync(process.argv[3],Buffer.from(dom.match(/<code>(.*?)<\/code>/s)[1],"base64"),{flag:"wx"});
 const report=JSON.parse(dom.match(/<pre>(.*?)<\/pre>/s)?.[1]??"null");
 console.log(JSON.stringify(report,null,2));
 if(!report||report.error||Object.values(report).reduce((n,x)=>n+x.frames,0)!==props.board.frames||
  Object.values(report).some(x=>!x.labels||x.failures))process.exitCode=1;
}finally{rmSync(folder,{recursive:true,force:true,maxRetries:4})}
