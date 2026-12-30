import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {validate} from "./contract.mjs";
import {actionList,chapters} from "./actions.mjs";
import {inspect,samples} from "./inspect-actions.mjs";

test("campaign probes follow the wide title without accepting the narrow rails",()=>{
 const rgb=Buffer.alloc(samples.length*640*360*3);
 for(const x of [688,1232]){
  for(let y=90;y<430;y+=3){
   const i=(samples.indexOf(59)*640*360+Math.floor(y/3)*640+Math.floor(x/3))*3;
   rgb.fill(255,i,i+3);
  }
 }
 assert.equal(inspect(rgb,"campaign").missing.some(k=>k.startsWith("rail-")),false);
 assert.ok(inspect(rgb,"reference").missing.includes("rail-756"));
 assert.throws(()=>inspect(rgb,"unknown"));
});
import {crossings} from "./tree-audit.mjs";
import {vocalMap} from "./audio-check.mjs";
import {mediaBrief} from "./media-brief.mjs";
test("object briefs validate media-specific zones and deliberate overlaps",()=>{
 const item={name:"Чашка",role:"Силуэт",box:[0,0,.7,1],time:[0,2],zones:[{part:"Край",detail:"Тонкий кант",check:"Не сливается с фоном"}]};
 for(const [kind,fields] of Object.entries({photo:["surface","light","optics"],video:["continuity","camera","beats"],mesh:["scale","geometry","surface"],voice:["identity","delivery","mix"],music:["form","tempo","mix"]})){
  const obj={...item,...Object.fromEntries(fields.map(x=>[x,"описание "+x]))};
  const b={kind,goal:"Проверка",output:"Пример",objects:[obj]};
  assert.ok(mediaBrief(b)["001.md"].includes("Край"));
  const other={...obj,name:"Знак",role:"Контраст",box:[.6,.1,.9,.8]};
  b.objects.push(other);
  assert.throws(()=>mediaBrief(b),/overlap/);
  b.joins=[{a:1,b:2,reason:"Знак на поверхности"}];
  assert.ok(mediaBrief(b)["layout.md"].includes("Знак на поверхности"));
  delete other[fields[0]];
  assert.throws(()=>mediaBrief(b),/REWORK/);
  assert.throws(()=>mediaBrief({...b,objects:[obj,obj]}),/duplicate/);
  assert.throws(()=>mediaBrief({...b,joins:[],objects:[{...obj,zones:[]}]}),/zones/);
 }
});
test("a listening map cannot follow an edit to another recording",()=>{
 const heard=vocalMap("4380d36e97f264d8dce2a092dffca328cc37d150298a78f3dd4fd45fa7606887");
 assert.equal(heard.length,2);
 assert.ok(heard.every(v=>v.basis==="audition-window"&&(v.end<22||v.start>26)));
 assert.ok(vocalMap("different").every(v=>v.basis==="guide"));
});
test("tree forks can share a joint but not cross between joints",()=>{
 assert.deepEqual(crossings([[[0,0],[1,1]],[[0,0],[1,3]]]),[]);
 assert.deepEqual(crossings([[[0,0],[1,1]],[[0,1],[1,0]]]),[[1,0]]);
});

test("frame probes reject a truncated or static handoff",()=>{
 assert.throws(()=>inspect(Buffer.alloc(0)),/Incomplete/);
 const blank=inspect(Buffer.alloc(samples.length*640*360*3));
 for(const key of ["pan-145","pan-155","pan-165","oscillation","feed-193","feed-221","wipeText","trail-268","trail-269","trail-270"])assert.ok(blank.missing.includes(key));
});

const board=JSON.parse(readFileSync(new URL("./direction.json",import.meta.url)));
test("chapter offsets remain integral across 20 minutes",()=>{
 const parts=chapters(Array(38).fill(board));
 assert.equal(parts.at(-1).end,38*968);
 assert.deepEqual(parts[1].join,[967,968]);
 assert.equal(parts[1].actions.find(a=>a.object==="press").contact,968+435);
 assert.throws(()=>chapters([board,{...board,project:{...board.project,fps:24}}]));
});
test("a missing or mistimed action rejects its shot",()=>{
 assert.throws(()=>actionList(board.scenes[0],{}));
 assert.throws(()=>actionList(board.scenes[0],{idea:[["text",1,77,80]]}));
 assert.deepEqual(actionList(board.scenes[4]).find(a=>a.object==="ripple").proof,[435,441,442,443,457]);
});
test("nine scenes, preview only, estimate unknown",()=>{
 const r=validate(board);
 assert.deepEqual([r.scenes,r.frames,r.mode,r.estimate],[9,968,"preview",null]);
});
const bad=[
 ["missing lens measurements", b=>delete b.scenes[3].motion.lens],
 ["unknown motion parent", b=>b.scenes[4].motion.card0.parent="ghost"],
 ["detached orbit", b=>delete b.scenes[4].motion.card7.parent],
 ["truncated motion proof", b=>b.scenes[4].motion.card0.to=440],
 ["measurement crosses cut", b=>b.scenes[6].motion.sheet.to=676],
 ["unordered poses", b=>b.scenes[4].tracks.spin[1][0]=430],
 ["missing pose", b=>delete b.scenes[4].tracks.spin],
 ["missing submit zoom", b=>delete b.scenes[4].tracks.zoom],
 ["placeholder", b=>b.project.source="TODO"],
 ["missing approval", b=>b.project.approval=""],
 ["aspect ratio", b=>b.project.ratio="9:16"],
 ["style frames", b=>b.project.styleFrames=[0,0,0]],
 ["gap", b=>b.scenes[1].start++],
 ["off beat", b=>b.scenes[4].cue.frame+=2],
 ["stagger", b=>b.scenes[0].layers.forEach(l=>l.enter.offset=0)],
 ["hero", b=>b.scenes[1].layers[1].role="accent"],
 ["wrong depth", b=>b.scenes[2].layers[2].z=1],
 ["no hold", b=>b.scenes[2].layers[1].hold.px=0],
 ["no exit", b=>b.scenes[2].layers[1].exit.ms=0],
 ["bad curve", b=>b.tokens.easing.move[0]=-1],
 ["invalid spring", b=>b.tokens.spring.mass=0],
 ["bad radius", b=>b.tokens.radius.inner++],
 ["invalid transition", b=>b.scenes[1].transition.frames=0],
 ["unreadable proof", b=>b.scenes[4].evidence.frame=0],
 ["negative padding", b=>b.scenes[0].geometry.clearance=-10],
 ["copy-paste", b=>{
  const [a,z]=b.scenes[0].layers;
  z.enter.action=a.enter.action;z.exit.action=a.exit.action;
 }],
 ["missing approval evidence", b=>b.project.production="release"],
 ["incomplete rights", b=>{
    b.project.production="release";b.clearance={approved:true,evidence:"internal ledger",approver:"producer"}
 }]
];
for(const [name,mutate] of bad)test("reject "+name,()=>{
 const b=structuredClone(board);
 mutate(b);
 assert.throws(()=>validate(b));
});
test("voice consent required for every recording",()=>{
 const b=structuredClone(board);
 b.project.production="release";b.audio.voice="recorded";
 b.clearance={approved:true,approver:"reviewer",evidence:"fixture",assets:
   ["visual","font","music","effects","voice"].map(kind=>({kind,source:"fixture",license:"test",evidence:"test",commercial:true}))};
 assert.throws(()=>validate(b),/asset rights/);
 b.clearance.assets.at(-1).consent="test agreement";
 assert.equal(validate(b).mode,"release");
});
import {schedule,trimSpeech} from "./mix.mjs";
test("voice timeline rejects overlaps and out-of-bounds recordings",()=>{
 const lines=JSON.parse(readFileSync(new URL("./narration.json",import.meta.url)));
 assert.equal(schedule(lines,board.project).length,8);
 lines[1].start=0;
 assert.throws(()=>schedule(lines,board.project));
 lines[1].start=81;
 lines.at(-1).end=board.project.frames+1;
 assert.throws(()=>schedule(lines,board.project));
});
import {jobs} from "./jobs.mjs";
test("work orders branch by scene, then rejoin",()=>{
 const graph=jobs(board);
 assert.equal(graph.filter(n=>n.id.startsWith("join/")).length,8);
 assert.equal(graph.filter(n=>n.id.startsWith("shot/")).length,9);
 assert(!graph.some(n=>n.id==="voice"));
 for(const {inputs:p} of graph.filter(n=>n.id.startsWith("shot/"))){
  assert(p.samples.includes(p.scene.evidence.frame));
  assert(p.samples.every(f=>f>=p.scene.start&&f<p.scene.end));
 }
});
test("repair only one scene and verify adjacent joins",()=>{
 const graph=jobs(board,"tree");
 assert.deepEqual(graph.filter(n=>n.id.startsWith("join/")).map(n=>n.id),["join/check/tree","join/tree/final"]);
 assert.equal(graph.filter(n=>n.inputs.reuse).length,8);
 assert.throws(()=>jobs(board,"absent"));
});
test("only silence may be trimmed",()=>{
 const pcm=Buffer.alloc(4000);
 assert.throws(()=>trimSpeech(pcm,1000,2),/Silent/);
 pcm.writeInt16LE(1000,200);pcm.writeInt16LE(-1000,2200);
 const cut=trimSpeech(pcm,1000,1.3);
 assert(cut.start<.1&&cut.end>1.1);
 assert.throws(()=>trimSpeech(pcm,1000,.9),/exceeds/);
});
test("preview voice planning cannot start a provider",()=>{
 const src=readFileSync(new URL("./scratch-voice.ps1",import.meta.url),"utf8");
 assert.match(src,/mode="plan-only"/);
 assert.doesNotMatch(src,/SpeechSynthesizer|Invoke-RestMethod|Start-Process|ais make/i);
 const repair=jobs(board,"tree");
 assert.deepEqual(repair.filter(n=>!n.reuseVerified).map(n=>n.id),["shot/tree","join/check/tree","join/tree/final","proof","review"]);
});
test("pre-dock wave needs a crest and an advancing tip",()=>{
 const rgb=Buffer.alloc(samples.length*640*360*3);
 for(const [f,end] of [[125,795],[133,1515]]){
  const paint=(x,y)=>{
   const i=(samples.indexOf(f)*640*360+Math.floor(y/3)*640+Math.floor(x/3))*3;
   rgb.fill(255,i,i+3);
  };
  for(let x=150;x<=end;x+=3)paint(x,540);
  assert.ok(inspect(rgb).missing.includes("crest-"+f));
  for(let x=240;x<340;x+=3)paint(x,500);
  const result=inspect(rgb);
  for(const key of ["crest-","wave-","tip-"])assert.ok(!result.missing.includes(key+f));
  for(let x=end;x<end+200;x+=3)paint(x,540);
  assert.ok(inspect(rgb).missing.includes("tip-"+f));
 }
});
