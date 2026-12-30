import {createHash} from "node:crypto";
import {createReadStream,lstatSync,readFileSync,writeFileSync,renameSync,copyFileSync,constants} from "node:fs";
import {dirname,join} from "node:path";
import {execFileSync} from "node:child_process";
import {fileURLToPath} from "node:url";
import {issues,plan} from "./brief.mjs";
import {failures,repairTasks} from "./performance.mjs";
import {validate} from "./contract.mjs";
import {checkSung,checkVoice} from "./audio-check.mjs";

export const marker="AIS_GEOMETRY ";
export function collectFrames(){
 const rows=new Map();
 return {
  onBrowserLog({text}){
   if(!text?.startsWith(marker))return;
   const row=JSON.parse(text.slice(marker.length));
   const previous=rows.get(row.frame);
   if(previous&&JSON.stringify(previous)!==JSON.stringify(row))row.issues.push({kind:"unstable"});
   rows.set(row.frame,row);
  },
  report(){return [...rows.values()].sort((a,b)=>a.frame-b.frame)}
 };
}
export function geometryErrors(rows,expected){
 if(!Array.isArray(rows)||rows.length!==expected.project.frames)return ["incomplete frame coverage"];
 const bad=[];
 for(const page of expected.pages){
  bad.push(...failures(rows,page));
  for(const [id,spec] of Object.entries(page.motion??{})){
   let first,moved=false;
   for(let f=spec.from;f<spec.to;f++){
    const m=rows[f]?.motion?.[id],v=m?.matrix;
    if(id==="sheet"&&f<665&&(!m||m.alpha<.98||!Array.isArray(v)||v[5]-415*v[3]<0||v[5]+415*v[3]>1080))
     bad.push("editor disappeared/"+f);
    if(!Array.isArray(v)||v.length!==6||!v.every(Number.isFinite)||v[0]*v[3]-v[1]*v[2]<=0||
       !Number.isFinite(m.radius)||m.radius<0||!Number.isFinite(m.alpha)||m.alpha<0||m.alpha>1||
       m.parent!==(spec.parent??null)){
     bad.push("layer/"+page.id+"/"+id+"/"+f);break
    }
    if(m.alpha<.02){bad.push("hidden layer/"+page.id+"/"+id+"/"+f);continue}
    let pose=[...v,m.radius];
    if(spec.parent){
     const base=rows[f].motion[spec.parent]?.matrix;
     if(!Array.isArray(base)||base.length!==6||!base.every(Number.isFinite)){
      bad.push("missing parent/"+id+"/"+f);break
     }
     const [a,b,c,d,x,y]=base,det=a*d-b*c;
     if(!(det>0)){bad.push("singular parent/"+id+"/"+f);break}
     const local=(u,w)=>[(d*u-c*w)/det,(a*w-b*u)/det];
     pose=[...local(v[0],v[1]),...local(v[2],v[3]),...local(v[4]-x,v[5]-y),m.radius/Math.hypot(a,b)];
    }
    first??=pose;
    if(pose.some((x,i)=>Math.abs(x-first[i])>.001))moved=true;
   }
   if(!moved)bad.push("frozen layer/"+page.id+"/"+id);
  }
  let visible=false;
  for(let f=page.start;f<page.end;f++){
   const r=rows[f];
   if(r?.frame!==f||r.scene!==page.id||!Array.isArray(r.issues)||r.issues.length||
      !Array.isArray(r.labels)||!Array.isArray(r.masks))bad.push("geometry/"+page.id+"/"+f);
   if(Array.isArray(r?.labels))for(const l of r.labels){
    if(!l||typeof l.text!=="string"||!l.text.trim()||!Array.isArray(l.box)||l.box.length!==4||
       !l.box.every(Number.isFinite)||l.box[0]>=l.box[2]||l.box[1]>=l.box[3]||
       !Number.isFinite(l.alpha)||l.alpha<=0||l.alpha>1||typeof l.protected!=="boolean"){
     bad.push("invalid label/"+f);break;
    }
    if(l.protected&&(l.box[0]<0||l.box[1]<0||l.box[2]>1920||l.box[3]>1080))bad.push("bounds/"+f);
    visible=true;
   }
  }
  if(!visible)bad.push("no label measurements/"+page.id);
 }
 return bad;
}
async function digest(file){
 const h=createHash("sha256");
 for await(const bytes of createReadStream(file))h.update(bytes);
 return h.digest("hex");
}
export function evidenceHash(job,answers,metrics,geometry){
 const {review,...decisions}=answers;
 return createHash("sha256").update(JSON.stringify({job,decisions,metrics,geometry})).digest("hex");
}
export function checkEvidence(props,job,answers,metrics,geometry,previewSha256){
 const expected=plan(props);
 const errors=issues(expected,answers,metrics);
 if(job.status!=="preview"||job.revision!==expected.revision)errors.unshift("outdated storyboard");
 if([metrics,answers,geometry].some(x=>x.previewSha256!==previewSha256)||geometry.revision!==expected.revision)errors.unshift("preview identity");
 errors.push(...geometryErrors(geometry.rows,expected));
 if(errors.length)throw Error("REWORK ("+errors.length+"): "+errors.slice(0,4).join(", "));
 const {clearance,review}=answers;
 const board=structuredClone(props.direction);
 board.project.production="release";
 board.clearance=clearance;
 validate(board);
 const evidenceSha256=evidenceHash(job,answers,metrics,geometry);
 if(review?.evidenceSha256!==evidenceSha256)throw Error("REWORK: пакет изменён, повторите просмотр");
 const named=s=>typeof s==="string"&&s.trim().length>=2;
 if(review?.decision!=="APPROVED"||!named(review.author)||!named(review.reviewer)||
   review.author.trim().toLowerCase()===review.reviewer.trim().toLowerCase()||
   !named(review.evidence)||review.previewSha256!==previewSha256||review.revision!==job.revision)
  throw Error("REWORK: требуется независимое решение по этой версии");
 return {previewSha256,evidenceSha256,revision:expected.revision,reviewer:review.reviewer,frames:geometry.rows.length};
}
export async function publish(dir,config,compile){
 const source=config.finalSource;
 if(!/^film-[0-9]{1,39}$/.test(source)||config.brief.trim()!=="+final "+source)throw Error("Invalid final source");

 function local(...parts){
  let file=dirname(dir);
  for(const name of [source,...parts]){
   file=join(file,name);
   let st;
   try{st=lstatSync(file)}catch{throw Error("REWORK: отсутствует "+name)}
   if(st.isSymbolicLink()||!(st.isDirectory()||st.isFile()))throw Error("Unexpected link or file");
  }
  return file;
 }
 const json=(...parts)=>JSON.parse(readFileSync(local(...parts),"utf8"));
 if(json("request.json").topic!==config.topic)throw Error("Wrong topic");
 const job=json("storyboard.json"),props=compile(structuredClone(job.client));
 if(job.client.local||job.client.bass){
  const analysis=fileURLToPath(new URL("./audio-production/beat_report.py",import.meta.url));
  const measured=JSON.parse(execFileSync("python",["-B",analysis,local("audio","song.wav")],{windowsHide:true,timeout:60000}));
  if(!measured.bass||measured.tempoConflict!==job.client.tempoConflict||JSON.stringify(measured.bass)!==JSON.stringify(job.client.bass)||
     JSON.stringify(measured.decision)!==JSON.stringify(job.client.tempoDecision))
   throw Error("REWORK: beat grid does not match the song");
 }
 if(job.client.local){
  local("audio","voice.json");
  const checker=fileURLToPath(new URL("./audio-production/voice_proof.py",import.meta.url));
  const verified=JSON.parse(execFileSync("python",["-B",checker,local("audio")],{windowsHide:true,timeout:60000}));
  if(verified.voiceSha256!==job.client.wav.voice||JSON.stringify(verified)!==JSON.stringify(job.client.narrator))
   throw Error("REWORK: narrator does not match the reviewed session");
 }
 for(const name of ["song","voice"])if(job.client[name]&&!job.client.wav?.[name])
  throw Error("REWORK: missing "+name+" stem");
 for(const [name,value] of Object.entries(job.client.wav??{})){
  if(!["song","voice"].includes(name)||await digest(local("audio",name+".wav"))!==value)
   throw Error("REWORK: изменена звуковая дорожка");
  if(name==="voice")checkVoice(local("audio","voice.wav"));
 }
 if(job.client.sung){
  if(!job.client.wav?.song||!job.client.wav.voice)throw Error("REWORK: нет исходных WAV");
  const report=checkSung(local(),props.board);
  if(report.rejects.length||JSON.stringify(report)!==JSON.stringify(json("audio-check.json")))throw Error("REWORK: звук");
 }
 const answers=json("brief","answers.json");
 const metrics=json("metrics.json"),geometry=json("geometry.json");
 const preview=local("preview.mp4");
 const index=json("brief","index.json");
 if(index.revision!==job.revision)throw Error("REWORK: версия брифа");
 const expected=plan(props);
 if(JSON.stringify(json("brief","director.json"))!==JSON.stringify(expected.directing))throw Error("REWORK: режиссура");
 for(const [i,page] of expected.pages.entries()){
  const section=json("brief",String(i+1).padStart(2,"0")+"-"+page.id+".json");
  if(JSON.stringify(section)!==JSON.stringify({...page,directing:expected.directing.scenes[i]}))throw Error("REWORK: "+page.id);
 }
 const proof=checkEvidence(props,job,answers,metrics,geometry,await digest(preview));
 const candidate=join(dir,"reviewed.mp4");
 copyFileSync(preview,candidate,constants.COPYFILE_EXCL);
 if(await digest(candidate)!==proof.previewSha256)throw Error("Preview changed");
 const run=(name,...args)=>execFileSync(process.execPath,[fileURLToPath(new URL(name,import.meta.url)),candidate,JSON.stringify(name==="verify.mjs"?props.direction.scenes.map(s=>s.cue.frame):props.board.outputFrame??[]),...args],
   {encoding:"utf8",windowsHide:true,timeout:90000});
 writeFileSync(join(dir,"measurements.log"),run("verify.mjs"));
 writeFileSync(join(dir,"actions.json"),run("inspect-actions.mjs",props.client.reference?"reference":"campaign"));
 writeFileSync(join(dir,"release.json"),JSON.stringify({...proof,source},null,2),{flag:"wx"});
 renameSync(candidate,join(dir,"final.mp4"));
}
export async function saveGeometry(dir,expected,collector){
 const rows=collector.report(),errors=geometryErrors(rows,expected);
 const previewSha256=await digest(join(dir,"preview.mp4"));
 writeFileSync(join(dir,"geometry.json"),JSON.stringify({revision:expected.revision,previewSha256,rows}));
 const tasks=rows.length===expected.project.frames?repairTasks(expected,rows):[];
 writeFileSync(join(dir,"review-status.json"),JSON.stringify({status:errors.length?"REWORK":"UNREVIEWED",previewSha256,errors,tasks},null,2));
}
