// Called by the queue. No message is evaluated as code or used as a path.
import {readFileSync,writeFileSync,existsSync,renameSync,mkdirSync,mkdtempSync,rmSync,lstatSync} from "node:fs";
import {join,dirname,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {execFileSync,spawnSync} from "node:child_process";
import {bundle} from "@remotion/bundler";
import {selectComposition,renderMedia,makeCancelSignal} from "@remotion/renderer";
import "./staging.js";
import {planFilm} from "./intake.mjs";
import {jobs} from "./jobs.mjs";
import {plan,writePlan} from "./brief.mjs";
import {masterClock} from "./actions.mjs";
import {synchronize} from "./beat-clock.mjs";
import {checkSung,checkVoice} from "./audio-check.mjs";
import {createHash} from "node:crypto";
import {copyFileSync} from "node:fs";
import {publish,collectFrames,saveGeometry} from "./release.mjs";
import {sound as foley} from "./sound.mjs";
import {motionScore,soundtrack} from "./score.mjs";
const here=dirname(fileURLToPath(import.meta.url));
export function compile(client){
 client.staging=AISStage.score(client.stage,client.staging);
 const direction=JSON.parse(readFileSync(join(here,"direction.json")));
 const board={frames:direction.project.frames,fps:direction.project.fps,clock:masterClock(direction),shots:direction.scenes.map(({start,end})=>({start,end}))};
 const rgb=client.accent.slice(1).match(/../g).map(x=>parseInt(x,16));
 client.ink=(rgb[0]*299+rgb[1]*587+rgb[2]*114<125000)?client.accent:"#103dff";
 client.nodes=[...client.labels,...["Идея","Форма","Ритм","Детали","Цвет","Результат"]].slice(0,6).map(s=>s.slice(0,12));
 client.lead=client.nodes[0];
 board.shots[4].caption=client.studio?"Что снимем в AIS?":client.reference?"Что создадим сегодня?":client.product;
 board.shots[5].caption=client.studio?"Реклама летней коллекции":client.reference?"Ролик о путешествии к морю":client.cta;
 board.shots[8].caption=client.brand;
 if(client.reference){
  const {editorLines}=globalThis.filmCopy(client);
  board.repairLine=[editorLines(1)[9],editorLines(0)[9]];
 }
 if(!client.reference){
  direction.project.name=client.brand;
  direction.project.source=client.host||"Бриф заказчика";
  direction.project.message=client.product;
  direction.project.goal=client.cta;
  direction.project.audience="Посетители сайта "+client.brand;
  direction.audio.transpose=client.seed%8-4;
  direction.audio.voice=client.voice?"voice.wav":"off";
  if(client.song){
   direction.audio.track="song.wav";
   direction.audio.rights="Клиентская дорожка, нужна проверка лицензии и разметки долей";
  }
  const focuses=[client.brand,client.lead,client.nodes.join(", "),"Всё связано.",client.product,client.brand,client.cta,"Связи проекта",client.cta];
  for(const [i,s] of direction.scenes.entries()){
   s.focus=focuses[i];s.layers[1].asset=s.focus;
  }
 }
 if(client.voice)direction.audio.voice="voice.wav";
 if(client.song)direction.audio.track="song.wav";
 if(client.studio){
  direction.project.name="AIS";
  direction.audio.voice="voice.wav";
  direction.audio.track="song.wav";
  direction.audio.rights="Локальный инструментал и системная читка. Требуется проверка прав перед публикацией.";
  if(client.sung){
   direction.audio.rights="Отдельные WAV песни и диктора. Требуется документальное подтверждение прав.";
   direction.audio.bpm=108;
   const beat=direction.project.fps*60/direction.audio.bpm;
   for(const scene of direction.scenes){
    const first=Math.ceil(scene.start/beat),last=Math.floor((scene.end-1)/beat);
    scene.cue.frame=Math.round(Math.max(first,Math.min(last,Math.round(scene.cue.frame/beat)))*beat);
   }
  }
  if(client.instrumental){
   direction.audio.track="score.wav";
   direction.audio.rights="Синтез AIS по сетке долей. Исходная песня исключена из микса. Проверить права на голос.";
  }
  const focuses=["Так много идей","Эскизы и дубли","Бриф и сценарий","В одной студии","Что снимем в AIS?","Очередь рендера","Сборка кадра","Структура проекта","От идеи до премьеры"];
  direction.scenes.forEach((s,i)=>{s.focus=focuses[i];s.layers[1].asset=s.focus});
 }
 direction.scenes[8].layers[1].enter.action="Три смены фразы по одной оси, сборка знака, посадка названия";
 if(client.bass){
  Object.assign(board,synchronize(board,client.bass));
  direction.audio.bpm=client.bass.bpm;
  direction.audio.pulseFrames=board.pulseFrames;
  direction.audio.offset=board.pulseFrames[0];
  for(const s of direction.scenes){
   const hits=board.pulseFrames.filter(t=>s.start<=t&&t<s.end);
   if(!hits.length)throw Error("REWORK: missing scene pulse "+s.id);
   s.cue.frame=hits.reduce((a,b)=>Math.abs(a-s.cue.frame)<=Math.abs(b-s.cue.frame)?a:b);
   s.cue.origin=client.bass.hitFrames.includes(s.cue.frame)?"bass":"projected";
  }
 }
 return {client,direction,board};
}
function stem(file,seconds,full){
 const stat=lstatSync(file);
 if(!stat.isFile()||stat.size>64*1024*1024)throw Error("Ожидается локальный WAV");
 const stream=JSON.parse(execFileSync("ffprobe",["-v","error","-f","wav","-show_streams","-of","json",file],{windowsHide:true,timeout:10000})).streams[0];
 if(!/^pcm_/.test(stream.codec_name)||!(+stream.duration>.1&&+stream.duration<=seconds+.03)||full&&+stream.duration<seconds-.03)
  throw Error("Проверьте длительность и формат WAV");
 return file;
}
export function mux(dir,temp,props){
 const {direction,client}=props;
 const length=props.board.frames/props.board.fps;
 const audioPlan={...direction.project,shots:direction.scenes,keyboard:AISStage.keyboard(props.board,client.reference)};
 const bed=join(temp,"score.wav");
 const args=["-v","error","-nostdin","-n","-i",join(temp,"video.mp4")];
 const useSong=client.song&&!client.instrumental;
 if(!useSong)writeFileSync(bed,client.instrumental?motionScore(props.board,direction):soundtrack(audioPlan,direction));
 const stems=join(dir,"audio");
 args.push("-f","wav","-i",useSong?stem(join(stems,"song.wav"),length,true):bed);
 if(client.voice)args.push("-f","wav","-i",stem(join(stems,"voice.wav"),length,false));
 let audio=client.voice?
  "[2:a]aresample=48000,highpass=f=75,apad,atrim=duration="+length+",loudnorm=I=-18:TP=-3:LRA=8,aresample=48000,asplit=2[v][ctrl];[1:a][ctrl]sidechaincompress=threshold=0.045:ratio=2:attack=70:release=520[bed];[bed][v]amix=inputs=2:duration=first:normalize=0,loudnorm=I=-16:TP=-2.5:LRA=9,aresample=48000[out]":
  "[1:a]loudnorm=I=-16:TP=-2.5:LRA=9,aresample=48000[out]";
 if(useSong){
  const keys=join(temp,"keyboard.wav");
  writeFileSync(keys,foley(audioPlan,true));
  args.push("-f","wav","-i",keys);
  const channel=client.voice?3:2;
  audio="[1:a]aresample=48000[track];["+channel+":a]aformat=sample_rates=48000:channel_layouts=stereo[keys];"+
    "[track][keys]amix=inputs=2:duration=first:normalize=0[withkeys];"+audio.replace("[1:a]","[withkeys]");
 }
 const target=join(dir,"review.mp4");
 const encode=(filter,path)=>execFileSync("ffmpeg",[...args,"-filter_complex",filter,"-map","0:v","-map","[out]","-t",String(length),"-c:v","copy","-c:a","aac","-b:a","192k","-movflags","+faststart",path],{windowsHide:true,timeout:90000});
 const first=join(temp,"mix-first.mp4");
 encode(audio,first);
 const probe=spawnSync("ffmpeg",["-hide_banner","-nostats","-i",first,"-af","ebur128=peak=true","-vn","-f","null","-"],{encoding:"utf8",windowsHide:true,timeout:90000,maxBuffer:2e6});
 const summary=probe.stderr?.split("Summary:").at(-1)||"";
 const level=Number(/I:\s+(-?\d+\.\d+) LUFS/.exec(summary)?.[1]);
 const peak=Number(/Peak:\s+(-?\d+\.\d+) dBFS/.exec(summary)?.[1]);
 const {targetLUFS,peakLimit}=JSON.parse(readFileSync(join(here,"direction.json"))).audio;
 const gain=Math.min(targetLUFS-level,peakLimit-.4-peak);
 if(probe.status!==0||!Number.isFinite(gain))throw Error("Не удалось измерить AAC");
 // Always encode from stems. The final file still passes the independent meter.
 if(Math.abs(gain)>.25)encode(audio.replace(/\[out\]$/,",volume="+gain.toFixed(2)+"dB[out]"),target);
 else copyFileSync(first,target);
 const report=spawnSync(process.execPath,[join(here,"verify.mjs"),target,JSON.stringify(props.direction.scenes.map(s=>s.cue.frame))],{windowsHide:true,timeout:90000,encoding:"utf8"});
 writeFileSync(join(dir,"measurements.log"),"First AAC "+level+" LUFS "+peak+" dBTP\n"+(report.stdout||"")+(report.stderr||""));
 if(report.status!==0)throw Error("Проверка ролика не пройдена. См. measurements.log");
 {
  const inspection=spawnSync(process.execPath,[join(here,"inspect-actions.mjs"),target,JSON.stringify(props.board.outputFrame??[]),client.reference?"reference":"campaign"],{windowsHide:true,timeout:90000,encoding:"utf8"});
  writeFileSync(join(dir,"actions.json"),inspection.stdout||"{}");
  if(inspection.status!==0)throw Error("Проверка действий не пройдена. См. actions.json");
 }
 const mix=report.stdout.match(/Mix ([-.\d]+) LUFS ([-.\d]+) dBTP/);
 if(!mix)throw Error("Нет измерений финального микса");
 writeFileSync(join(dir,"eval.json"),JSON.stringify({schema:1,kind:"motion",status:"TECHNICAL_PASS",review:"pending",frames:props.board.frames,lufs:Number(mix[1]),truePeak:Number(mix[2])},null,2));
 renameSync(target,join(dir,"preview.mp4"));
}
export async function prepare(config){
 const [command,...args]=config.brief.trim().split(/\r?\n/);
 const local=command==="+ais-local";
 const sung=local||config.brief.trim()==="+ais-song";
 const studio=sung||config.brief.trim()==="+ais";
 const client=await planFilm({...config,brief:studio?"От идеи до премьеры\nБриф|Сайт|Эскиз|Сценарий|Таймлайн|Рендер\nСоздать ролик":config.brief.replace(/^\+reference\n/,"")});
 if(local&&args.length){
  const choice=JSON.parse(args.join("\n"));
  if(!choice||typeof choice.model!=="string"||choice.model.length>96||
     !/^[a-z0-9][a-z0-9._:-]*(?:\/[a-z0-9][a-z0-9._:-]*)?$/i.test(choice.model)||
     !choice.score||Object.keys(choice).some(key=>!["model","score"].includes(key)))throw Error("Invalid local score");
  client.staging=AISStage.score("story",choice.score);
  if(client.staging.prompt!=="story")throw Error("AIS requires the poster orbit");
  client.stageModel=choice.model;
 }
 client.studio=studio;
 client.sung=sung;
 client.local=local;
 if(local&&config.instrumental===true)client.instrumental=true;
 client.voice=studio||config.voice===true;
 client.song=studio||config.song===true;
 client.reference=studio||config.brief.startsWith("+reference\n");
 if(client.reference)client.brand="AIS";
 return compile(client);
}
async function run(){
 const dir=resolve(process.argv[2]);
 const config=JSON.parse(readFileSync(join(dir,"request.json"),"utf8"));
 const progress=(percent)=>writeFileSync(join(dir,"progress"),String(percent));
 const {cancelSignal}=makeCancelSignal();

 progress(2);
 if(config.finalSource!=null||config.brief.trim().startsWith("+final")){
  await publish(dir,config,compile);
  progress(100);
  return;
 }
 const props=await prepare(config);
 const {client}=props,studio=client.studio&&!client.sung;
 if(!studio&&(client.song||client.voice)){
  mkdirSync(join(dir,"audio"));
  if(client.local){
   if(!process.argv[3])throw Error("AIS: отсутствует корень данных");
   progress(4);
   writePlan(join(dir,"planning"),plan(props));
   const log=join(dir,"production-error.log");
   const result=spawnSync("python",["-B",join(here,"audio-production","produce.py"),"--root",process.argv[3],"--out",join(dir,"audio")],
     {windowsHide:true,encoding:"utf8",timeout:6300000});
   if(result.status!==0){
    writeFileSync(log,result.stderr||result.error?.message||"audio failed");
    const reason=result.stderr?.trim().split("\n").at(-1)??"";
    if(reason.includes("Missing or incomplete weights"))throw Error("AIS audio: загрузка моделей не завершена");
    if(reason.includes("GPU memory"))throw Error("AIS audio: недостаточно видеопамяти");
    throw Error("AIS audio: сбой генерации. Проверьте audio/production.log и production-error.log");
   }
  }
  client.wav={};
  for(const name of ["song","voice"])if(client[name]){
   const file=name+".wav",target=join(dir,"audio",file);
   const source=stem(client.local?target:join(dir,"..",file),props.board.frames/props.board.fps,name==="song"||client.sung);
   if(!client.local)copyFileSync(source,target);
   if(name==="voice")checkVoice(target);
   client.wav[name]=createHash("sha256").update(readFileSync(target)).digest("hex");
  }
 }
 if(client.song&&!studio){
  const rhythm=JSON.parse(execFileSync("python",["-B",join(here,"audio-production","beat_report.py"),join(dir,"audio","song.wav")],{windowsHide:true,timeout:60000,encoding:"utf8"}));
  if(client.local){
   client.narrator=JSON.parse(execFileSync("python",["-B",join(here,"audio-production","voice_proof.py"),join(dir,"audio")],{windowsHide:true,timeout:60000}));
  }
  if(rhythm.bass){
   client.tempoConflict=rhythm.tempoConflict;
   client.tempoDecision=rhythm.decision;
   client.bass=rhythm.bass;
   Object.assign(props,compile(client));
   writeFileSync(join(dir,"beat-clock.json"),JSON.stringify(props.board.clock,null,2));
  }else if(client.local)throw Error("REWORK: missing reliable beat grid");
 }
 if(client.sung){
  const report=checkSung(dir,props.board);
  writeFileSync(join(dir,"audio-check.json"),JSON.stringify(report,null,2));
  if(report.rejects.length)throw Error("REWORK: "+report.rejects[0]);
 }
 const tasks=jobs(props.direction);
 let brief;


 const browserExecutable=[process.env.AIS_CHROME,join(process.env.ProgramFiles||"","Google/Chrome/Application/chrome.exe"),join(process.env["ProgramFiles(x86)"]||"","Microsoft/Edge/Application/msedge.exe")].find(p=>p&&existsSync(p));
 if(!browserExecutable)throw Error("Укажите AIS_CHROME");
 const temp=mkdtempSync(join(dir,"work-"));
 try{
  if(studio){
   const reading=join(dir,"reading");
   mkdirSync(reading);
   const settings={windowsHide:true,timeout:90000};
   try{
    execFileSync("powershell.exe",["-NoProfile","-NonInteractive","-File",join(here,"ais-voice.ps1"),reading],settings);
    execFileSync("python",["-B",join(here,"arrange.py"),join(dir,"audio"),"--reading",reading,"--narration",join(here,"narration-ais.json")],settings);
   }catch(error){
    writeFileSync(join(dir,"audio-error.log"),error.stderr||error.message);
    throw Error("Сбой звука AIS. См. audio-error.log");
   }
  }
  if(studio){
   client.wav=Object.fromEntries(["song","voice"].map(name=>[name,createHash("sha256").update(readFileSync(join(dir,"audio",name+".wav"))).digest("hex")]));
   checkVoice(join(dir,"audio","voice.wav"));
  }
  brief=plan(props);
  writePlan(dir,brief);
  writeFileSync(join(dir,"storyboard.json"),JSON.stringify({status:"preview",review:"UNREVIEWED",brief:"brief/index.json",revision:brief.revision,client,orders:tasks},null,2));
  progress(6);
  const serveUrl=await bundle({entryPoint:join(here,"composition.jsx"),outDir:join(temp,"dist"),publicDir:null,enableCaching:false});
  const collector=collectFrames();
  const opts={serveUrl,browserExecutable,inputProps:props,logLevel:"error",onBrowserLog:collector.onBrowserLog,chromiumOptions:{disableWebSecurity:false}};
  const composition=await selectComposition({...opts,id:"ClientFilm"});
  let last=0;
  await renderMedia({...opts,composition,codec:"h264",imageFormat:"png",pixelFormat:"yuv420p",colorSpace:"bt709",crf:16,concurrency:2,muted:true,
   outputLocation:join(temp,"video.mp4"),cancelSignal,
   onProgress:({progress:p})=>{const n=Math.floor(10+p*80);if(n>last){last=n;progress(n)}}});
  progress(94);mux(dir,temp,props);
  await saveGeometry(dir,brief,collector);
  progress(100);
 }finally{
  rmSync(temp,{recursive:true,force:true,maxRetries:3});
 }
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 run().then(()=>process.exit(0)).catch(err=>{
  const msg=String(err.message).split("\n")[0].slice(0,180);
  console.error(msg);
  writeFileSync(join(resolve(process.argv[2]),"error.log"),msg);
  process.exit(1);
 });
}
