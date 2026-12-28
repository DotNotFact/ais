import test from "node:test";
import assert from "node:assert/strict";
import {collectFrames,geometryErrors,publish,marker} from "./release.mjs";
test("the editor must not disappear or jump outside the frame during rendering",()=>{
 const expected={project:{frames:3},pages:[{id:"check",start:0,end:3,motion:{sheet:{from:0,to:3}}}]};
 const rows=[0,1,2].map(frame=>({frame,scene:"check",labels:[{text:"T",alpha:1,protected:true,box:[1,1,2,2]}],issues:[],masks:[],
  motion:{sheet:{matrix:[1,0,0,1,960+frame,540],radius:0,parent:null,alpha:1}}}));
 assert.deepEqual(geometryErrors(rows,expected),[]);
 rows[1].motion.sheet.alpha=0;
 assert.ok(geometryErrors(rows,expected).includes("editor disappeared/1"));
 rows[1].motion.sheet.alpha=1;rows[1].motion.sheet.matrix[5]=1100;
 assert.ok(geometryErrors(rows,expected).includes("editor disappeared/1"));
});
test("motion needs visible measurements on every requested frame",()=>{
 const expected={project:{frames:2},pages:[{id:"A",start:0,end:2,motion:{fan:{from:0,to:2}}}]};
 const rows=[0,1].map(frame=>({frame,scene:"A",labels:[{text:"T",alpha:1,protected:true,box:[1,1,2,2]}],issues:[],masks:[],
  motion:{fan:{matrix:[1,0,0,1,frame,0],radius:0,parent:null,alpha:1}}}));
 assert.deepEqual(geometryErrors(rows,expected),[]);
 expected.pages[0].motion.card={from:0,to:2,parent:"fan"};
 for(const r of rows)r.motion.card={...r.motion.fan,parent:"fan",matrix:[1,0,0,1,r.frame+40,0]};
 assert.ok(geometryErrors(rows,expected).includes("frozen layer/A/card"));
 rows[1].motion.card.matrix[4]+=2;
 assert.deepEqual(geometryErrors(rows,expected),[]);
 delete expected.pages[0].motion.card;
 const layer=rows[1].motion.fan;
 for(const change of [{matrix:[1,0,0,1,0,0]},{alpha:0},{matrix:[0,0,0,0,0,0]},{radius:NaN},{parent:"other"}]){
  rows[1].motion.fan={...layer,...change};assert.ok(geometryErrors(rows,expected).length);
 }
 delete rows[1].motion;
 assert.ok(geometryErrors(rows,expected).length);
});
import {prepare,compile} from "./film.mjs";
import {plan,issues} from "./brief.mjs";
import {jobs} from "./jobs.mjs";
import {levels,audioReport,checkVoice} from "./audio-check.mjs";
import {execFileSync} from "node:child_process";
import {validate} from "./contract.mjs";
test("reference narration is a voice task and needs voice consent",async()=>{
 const {direction}=await prepare({brief:"+reference\nЗаголовок",topic:"Демо",voice:true});
 assert.equal(direction.audio.voice,"voice.wav");
 assert.ok(jobs(direction).some(j=>j.id==="voice"));
 direction.project.production="release";
 direction.clearance={approved:true,evidence:"registry",approver:"test",assets:["visual","font","music","effects","voice"].map(kind=>({kind,commercial:true,source:"studio",evidence:"check",license:"test"}))};
 assert.throws(()=>validate(direction),/asset rights/);
 direction.clearance.assets.at(-1).consent="signed";
 assert.doesNotThrow(()=>validate(direction));
});
test("silent speech fails even for ordinary ads before music is mixed",()=>{
 const tmp=mkdtempSync(join(tmpdir(),"ais-speech-"));
 try{
  const file=join(tmp,"silent.wav");
  execFileSync("ffmpeg",["-v","error","-f","lavfi","-i","anullsrc","-t","1",file]);
  assert.throws(()=>checkVoice(file),/silent voice stem/);
 }finally{rmSync(tmp,{recursive:true,force:true})}
});
test("visible endpoints cannot hide a missing card",()=>{
 const p={project:{frames:3},pages:[{id:"A",start:0,end:3,motion:{card:{from:0,to:3}}}]};
 const rows=[0,1,2].map(frame=>({frame,scene:"A",masks:[],labels:[],issues:[],motion:{card:{alpha:frame===1?0:1,matrix:[1,0,0,1,frame,0],parent:null,radius:0}}}));
 assert.ok(geometryErrors(rows,p).includes("hidden layer/A/card/1"));
});

test("scene markers, measured tempo and conflict resolution stay linked",async()=>{
 const {client}=await prepare({brief:"+ais-local",topic:"AIS"});
 client.bass={bpm:120,hitFrames:Array.from({length:50},(_,i)=>145+15*i)};
 client.tempoConflict=true;
 const props=compile(client),spec=plan(props);
 assert.ok(jobs(props.direction).length);
 for(const s of props.direction.scenes){
  assert.ok(props.board.pulseFrames.includes(s.cue.frame));
  assert.equal(s.cue.origin,client.bass.hitFrames.includes(s.cue.frame)?"bass":"projected");
 }
 const answers={audio:{measuredBpm:108}};
 const errors=issues(spec,answers);
 assert.ok(errors.includes("tempo unverified or mismatched"));
 assert.ok(errors.includes("audio/tempoReview"));
 answers.audio.measuredBpm=120;
 answers.audio.tempoReview="Сверены атаки в начале и конце";
 assert.ok(!issues(spec,answers).includes("audio/tempoReview"));
 assert.ok(!issues(spec,answers).includes("tempo unverified or mismatched"));
});

test("a loud music mix cannot hide silent voice slots",()=>{
 const pcm=Buffer.alloc(3200*3);
 pcm.writeInt16LE(26000,3200);
 const voice=levels(pcm,3);
 const report=audioReport([-45,-10,-20],voice,[{start:0,end:1},{start:1,end:2}],{hit:{contact:1}});
 assert.deepEqual(report.rejects,["silent speech at 0"]);
 assert.equal(report.contacts[0].relativeRiseFrame,0);
 assert.deepEqual(audioReport([-15,-15,-15],voice,[],{hit:{contact:1}}).rejects,["no attack near hit at 1"]);
 assert.deepEqual(audioReport([-45,-10,-20],voice,[],{},[{start:1/30,end:2/30}]).rejects,["speech overlaps singing at 1"]);
});
import {mkdtempSync,existsSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";

test("reject invalid source before writing a master",async()=>{
 const dir=mkdtempSync(join(tmpdir(),"ais-gate-"));
 try{
  for(const id of ["../film-1","film-1/x","film-9999999999999999999999999999999999"])
   await assert.rejects(publish(dir,{finalSource:id,brief:"+final "+id},compile),/Invalid|REWORK/);
  assert.equal(existsSync(join(dir,"final.mp4")),false);
 }finally{rmSync(dir,{recursive:true,force:true})}
});
test("missing, invalid, overlapping or unstable frames stop release",()=>{
 const c=collectFrames();
 const p={pages:[{id:"A",start:0,end:1}],project:{frames:1}};
 const row={frame:0,scene:"A",masks:[],labels:[{text:"Test",box:[100,100,200,200],alpha:1,protected:true}],issues:[]};
 for(const rows of [[],[{...row,labels:[null]}],[{...row,issues:[{kind:"overlap"}]}],[{...row,frame:1}]])
  assert.ok(geometryErrors(rows,p).length);
 c.onBrowserLog({text:marker+JSON.stringify(row)});
 assert.deepEqual(geometryErrors(c.report(),p),[]);
 c.onBrowserLog({text:marker+JSON.stringify({...row,masks:[{}]})});
 assert.ok(geometryErrors(c.report(),p).length);
});
test("sung production uses 108 bpm, explicit stems, distinct narration and no scratch fallback",async()=>{
 const props=await prepare({topic:"AIS",brief:"+ais-song"});
 assert.ok(jobs(props.direction).length);
 const b=plan(props),items=b.pages.flatMap(p=>p.items);
 assert.equal(b.sound.voice,"external");
 assert.equal(b.sound.plannedBpm,108);
 assert.equal(new Set(items.filter(x=>x.kind==="vocal").map(x=>x.id)).size,23);
 assert.equal(new Set(items.filter(x=>x.kind==="speech").map(x=>x.id.split(".")[1])).size,8);
 for(const note of items.filter(x=>x.kind==="vocal"))
  assert.ok(!items.some(x=>x.kind==="speech"&&x.start<note.end&&x.end>note.start));
 const errors=issues(b,{audio:{measuredBpm:108}});
 assert.ok(!errors.some(x=>x.includes("tempo")));
 assert.ok(errors.includes("audio/song identity")&&errors.includes("audio/voice identity"));
 assert.ok(errors.includes("vocal audition missing"));
});

test("a single transient cannot pass a Russian narration slot",()=>{
 const song=Array(40).fill(-21),voice=Array(40).fill(-90);
 const lines=[{start:0,end:40,text:"Выберите стиль."}];
 voice[17]=-10;
 assert.match(audioReport(song,voice,lines,{}).rejects[0],/transient/);
 voice.fill(-22,5,32);
 const report=audioReport(song,voice,lines,{});
 assert.deepEqual(report.rejects,[]);
 assert.equal(report.speech[0].onset,5);
 assert.equal(report.speech[0].offset,32);
 assert.equal(report.speech[0].russianVowels,5);
 assert.throws(()=>audioReport(song,voice,[{start:0,end:42}],{}));
});
