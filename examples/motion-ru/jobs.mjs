// Compile a validated board into independent work orders. Nothing is sent to a service.
import {readFileSync} from "node:fs";
import {pathToFileURL} from "node:url";
import {validate} from "./contract.mjs";
import {actionList} from "./actions.mjs";

export function jobs(brief,repair=null){
 validate(brief);
 const {project,audio,tokens,scenes}=brief;
 const idx=scenes.findIndex(s=>s.id===repair);
 if(repair!==null&&idx<0)throw Error("Unknown shot");
 const graph=[];
 const push=(id,needs,deliverable,inputs={})=>{
  if(graph.some(n=>n.id===id)||needs.some(k=>!graph.some(n=>n.id===k)))throw Error("Invalid order: "+id);
  const reuse=repair!==null&&["intake","script","style","music","voice","animatic","mix"].includes(id);
  graph.push({id,needs,deliverable,inputs,reuseVerified:reuse||inputs.reuse===true});
 };
 push("intake",[],"Проверить факты, цель, запреты и принимающего",{project});
 push("script",["intake"],"Сценарий и утверждённые формулировки",{shots:scenes.map(({id,intent,focus})=>({id,intent,focus}))});
 push("style",["script"],"Три ключевых кадра и крайние состояния текста",{frames:project.styleFrames,tokens});
 push("music",["script"],"Оригинальная тема, развитие, разрешение, маркеры долей и права",{audio,markers:scenes.map(s=>s.cue)});
 if(audio.voice!=="off")push("voice",["script"],"Читка, паузы, ударные слоги и согласие исполнителя",{source:audio.voice});
 const sound=audio.voice==="off"?["music"]:["music","voice"];
 push("animatic",["style",...sound],"Сверить речь, акценты и длину чтения с черновым монтажом");
 const renders=[];
 for(const [i,s] of scenes.entries()){
  const id="shot/"+s.id;
  renders.push(id);
  if(repair!==null&&i!==idx){
   push(id,[],"Использовать проверенный кадр предыдущей версии",{reuse:true});
   continue;
  }
  const neighbor=other=>other?{id:other.id,focus:other.focus,transition:other.transition}:null;
  const timing=s.layers.map(l=>{
   const begin=s.start+l.enter.offset;
   const landed=begin+Math.round(l.enter.ms*project.fps/1000);
   const leaving=s.transition.kind==="hold"?null:s.end-Math.round(l.exit.ms*project.fps/1000);
   if(landed>=(leaving??s.end))throw Error("No reading time: "+l.id);
   return {id:l.id,begin,landed,leaving};
  });
  const samples=new Set([s.start,s.end-1,s.cue.frame,s.evidence.frame]);
  const actions=actionList(s);
  for(const a of actions)for(const f of a.proof)samples.add(f);
  for(const {begin,landed,leaving} of timing)for(const f of [begin,landed,leaving]){
   if(f===null)continue;
   for(const at of [f-1,f,f+1])if(at>=s.start&&at<s.end)samples.add(at);
  }
  push(id,["animatic"],"Сверить постановку слоя с кадрами входа, выдержки и выхода",{
   brief:"brief/"+String(i+1).padStart(2,"0")+"-"+s.id+".json",
   previous:neighbor(scenes[i-1]),scene:s,next:neighbor(scenes[i+1]),timing,actions,samples:[...samples].sort((a,b)=>a-b)
  });
 }
 const seams=[];
 for(let i=1;i<scenes.length;i++){
  if(repair!==null&&idx!==i-1&&idx!==i)continue;
  const id="join/"+scenes[i-1].id+"/"+scenes[i].id;
  seams.push(id);
  push(id,[renders[i-1],renders[i]],"Проверить передачу фокуса и отсутствие вспышки",{frame:scenes[i].start});
 }
 push("mix",sound,"Раздельные дорожки и измерения громкости");
 push("proof",["mix",...renders,...seams],"Контрольное видео, отчёт о границах и просмотр на целевом экране");
 push("review",["proof"],"Проверить бриф, метрики, права и запросить независимый просмотр",{mode:project.production,check:"node review-brief.mjs check JOB METRICS",approval:false});
 return graph;
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 const b=JSON.parse(readFileSync(process.argv[2]||"direction.json"));
 console.log(JSON.stringify(jobs(b,process.argv[3]??null),null,2));
}
