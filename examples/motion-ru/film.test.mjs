import test from "node:test";
import assert from "node:assert/strict";
import {extract,planFilm,siteUrl,publicIP} from "./intake.mjs";
import {compile} from "./film.mjs";
import {readFileSync} from "node:fs";
import {jobs} from "./jobs.mjs";
import {plan as makeBrief} from "./brief.mjs";
import {synchronize} from "./beat-clock.mjs";
test("local instrumental follows the edit without replacing an explicit song by default",async()=>{
 const {prepare}=await import("./film.mjs");
 const {motionScore}=await import("./score.mjs");
 const config={topic:"AIS",brief:"+ais-local"};
 assert.equal((await prepare(config)).direction.audio.track,"song.wav");
 const {board,direction}=await prepare({...config,instrumental:true});
 assert.equal(direction.audio.track,"score.wav");
 const wav=motionScore(board,direction);
 assert.equal(wav.length,44+48000*2*board.frames/board.fps);
 const attack=frame=>{
  let energy=0;
  for(let i=0;i<240;i++){
   const offset=44+2*(frame*1600+i);
   energy+=Math.abs(wav.readInt16LE(offset)-wav.readInt16LE(offset-2));
  }
  return energy;
 };
 for(const f of [42,47,52])assert.ok(attack(f)>attack(f-1)*2);
});
test("every scene has distinct controlled motion and recipe scores fail closed",async()=>{
 const staging={...AISStage.score()};
 const modes=AISStage.ids.map(style=>AISStage.direct(AISStage.score(style)));
 for(const id of AISStage.scenes){
  const values=modes.map(m=>{
   const {style,...params}=m[id];
   return JSON.stringify(id==="prompt"?AISStage.card(style,448,1):params)
  });
  assert.equal(new Set(values).size,3,id)
 }
 for(const m of modes)assert.ok(m.network.amplitude>=60);
 const request=score=>planFilm({topic:"Демо",brief:"+recipe "+JSON.stringify({
  product:"Новая глава",labels:["А","Б","В","Г","Д","Е"],cta:"Смотреть",staging:score})});
 staging.tree="craft";
 const client=await request(staging);
 const props=compile(client);
 assert.deepEqual(makeBrief(props).pages.map(p=>p.staging),Object.values(staging));
 for(const bad of [{},null,{...staging,other:"craft"},{...staging,iris:"constructor"},{...staging,iris:["story"]}])
  await assert.rejects(request(bad),/staging/);
});
test("three deterministic stage layouts are selectable but code is not",async()=>{
 const poses=new Set();
 for(const stage of ["story","craft","interface"]){
  const recipe={product:"Новая глава",labels:["А","Б","В","Г","Д","Е"],cta:"Смотреть",stage};
  const client=await planFilm({topic:"Демо",brief:"+recipe "+JSON.stringify(recipe)});
  assert.equal(client.stage,stage);
  const frame=()=>Array.from({length:12},(_,i)=>AISStage.card(stage,455,i));
  const a=frame();
  AISStage.card(stage,477,0);
  assert.deepEqual(frame(),a);
  assert.equal(new Set(a.map(x=>JSON.stringify([x.x,x.y]))).size,12);
  poses.add(JSON.stringify(a));
  await assert.rejects(planFilm({topic:"Демо",brief:"+recipe "+JSON.stringify({...recipe,stage:"__proto__"})}),/stage/);
 }
 assert.equal(poses.size,3)
});
test("short model recipe compiles to the same board, motion constraints and jobs as direct input",async()=>{
 const labels=["Кадры","Текст","Цвет","Звук","Голос","Рендер"];
 const recipe={product:"От идеи до премьеры",labels,cta:"Создать ролик"};
 const read=()=>assert.fail("no network");
 const model=r=>planFilm({topic:"Кино",brief:"+recipe\n"+JSON.stringify(r)},read);
 const direct=compile(await planFilm({topic:"Кино",brief:[recipe.product,labels.join("|"),recipe.cta].join("\n")},read));
 for(const r of [recipe,{cta:recipe.cta,labels,product:recipe.product},{...recipe,product:" "+recipe.product}]){
  const result=compile(await model(r));
  assert.deepEqual(result,direct);
  assert.deepEqual(jobs(result.direction),jobs(direct.direction));
 }
 for(const patch of [{fps:2},{labels:labels.slice(1)},{labels:Array(6).fill("a")},{cta:"+final 1"},{product:"https://test.invalid"},{labels:[...labels.slice(1),"слишком длинная подпись"]}])
  await assert.rejects(model({...recipe,...patch}),/recipe/);
});

test("offbeats use the measured onset without crossing section edges",()=>{
 const board={fps:30,frames:180,shots:[{start:0,end:180}],
  clock:{mark:{object:"mark",begin:33,contact:44,end:54}}};
 const bass={bpm:112.5,hitFrames:[4,20,36,52,68,84,100,116,132,148]};
 const offbeatFrames=[null,null,41,null,null,null,null,null,null];
 assert.equal(synchronize(board,bass).clock.mark.contact,44);
 const measured=synchronize(board,{...bass,offbeatFrames});
 assert.equal(measured.clock.mark.contact,41);
 assert.equal(measured.clock.mark.beat,"attack");
 assert.equal(measured.sourceFrame[41],44);
 const nearKick={...board,clock:{mark:{...board.clock.mark,contact:39}}};
 assert.equal(synchronize(nearKick,{...bass,offbeatFrames}).clock.mark.contact,36);
 assert.throws(()=>synchronize(board,{...bass,offbeatFrames:[41]}),/offbeat/);
 for(const bad of [36,52,49,41.5,"41"]){
  const copy=offbeatFrames.slice();copy[2]=bad;
  assert.throws(()=>synchronize(board,{...bass,offbeatFrames:copy}),/offbeat/);
 }
});

test("beat retiming binds actual renderer frames, proof samples and brief without moving cuts",async()=>{
 const client=await planFilm({topic:"AIS",brief:"От идеи до премьеры"});
 const base=compile({...client,reference:true,studio:true,sung:true,song:true,voice:true});
 const outputs=[];
 for(const shift of [0,2,-3]){
  const bass={bpm:108,hitFrames:Array.from({length:46},(_,i)=>Math.round(134+i*50/3)+shift)};
  const props=compile({...base.client,bass}),{board}=props;
  const pages=makeBrief(props).pages;
  for(const s of pages){
   assert.equal(board.sourceFrame[s.start],s.start);
   assert.equal(board.sourceFrame[s.end-1],s.end-1);
   for(const a of s.items.filter(x=>x.kind==="action")){
    const original=base.board.clock[a.id];
    assert.equal(board.sourceFrame[a.contact],original.contact);
    assert.equal(board.outputFrame[original.contact],a.contact);
    assert.equal(board.clock[a.id].contact,a.contact);
    assert.ok(a.samples.includes(a.contact));
    assert.ok(s.start<=a.start&&a.start<a.contact&&a.contact<a.end&&a.end<=s.end);
    if(a.beat==="bass")assert.ok(bass.hitFrames.includes(a.contact));
   }
  }
  assert.ok(board.sourceFrame.every((t,i,all)=>Number.isFinite(t)&&(!i||t>all[i-1])));
  assert.ok(board.clock["vertical-pair"].beat!=="bass");
  const card=board.clock.cards;
  assert.deepEqual([card.begin,card.end],AISStage.cardBounds());
  assert.deepEqual([card.proof[0],card.proof.at(-1)],[436,495]);
  outputs.push(board.clock.cards.contact);
 }
 assert.equal(new Set(outputs).size,3);
 assert.throws(()=>synchronize(base.board,{bpm:108,hitFrames:Array(12).fill(200)}),/beat grid/);
 assert.throws(()=>synchronize(base.board,{bpm:108,hitFrames:Array.from({length:13},(_,i)=>100+i*9)}),/irregular/);
});

const html='<html><head><title>Студия | Сервис</title><meta name="theme-color" content="#eecbee"></head><body><main><h1>Печать на бумаге</h1><h2>Плакаты</h2><h2>Афиши</h2><a>Заказать</a><script>window.location="https://invalid/"</script><div hidden><h2>private</h2></div></main></body></html>';
test("studio ad uses its own copy and complete non-overlapping Russian voice slots",async()=>{
 const client=await planFilm({topic:"AIS",brief:"От идеи до премьеры"},()=>assert.fail("no network"));
 const {direction,board}=compile({...client,reference:true,studio:true,song:true,voice:true});
 assert.equal(direction.audio.voice,"voice.wav");
 assert.equal(direction.audio.track,"song.wav");
 assert.match(board.shots[4].caption,/AIS/);
 assert.ok(!board.shots[5].caption.includes("путешествии"));
 assert.ok(jobs(direction).some(j=>j.id==="voice"));
 const slots=JSON.parse(readFileSync(new URL("./narration-ais.json",import.meta.url)));
 assert.equal(slots.length,13);
 let previous=0;
 for(const {start,end,text} of slots){
  assert.ok(Number.isInteger(start)&&Number.isInteger(end)&&start>=previous&&end>start&&end<=board.frames);
  assert.match(text,/[а-яё]/i);
  previous=end;
 }
});
test("only publicly routable HTTPS origins",()=>{
 for(const bad of ["http://example.org","https://127.1","https://[::1]","https://example.test:444/","https://usr:pwd@example.test","https://example.test/?secret=1","file:///tmp/x","https://a.internal"])assert.throws(()=>siteUrl(bad));
 for(const address of ["127.0.0.2","::1","10.9.9.1","192.168.11.5","169.254.169.254","0.0.0.0","172.16.0.1","100.65.0.1","224.0.0.1"])assert.equal(publicIP(address),false);
 assert.equal(publicIP("93.184.216.34"),true);
});
test("site -> text and structure, never page scripts",async()=>{
 assert.deepEqual(extract(html).labels,["Плакаты","Афиши"]);
 const client=await planFilm({topic:"Заказ",brief:"https://example.org"},async url=>{
  assert.equal(url.hostname,"example.org");return html;
 });
 assert.equal(client.brand,"Студия");
 assert.equal(client.cta,"Заказать");
 const props=compile(client);
 assert.equal(props.board.shots[4].caption,"Печать на бумаге");
 assert.equal(jobs(props.direction).filter(j=>j.id.startsWith("shot/")).length,9);
 assert(!JSON.stringify(props).includes("window.location"));
});
test("empty site, invalid header and runaway text blocked",async()=>{
 await assert.rejects(planFilm({topic:"empty",brief:"https://example.org"},async()=>"<script>bad()</script>"));
 await assert.rejects(planFilm({topic:"empty",brief:"+voice"}));
 await assert.rejects(planFilm({topic:"empty",brief:"a".repeat(4001)}));
});
test("manual corrections win, voice and music require explicit choices",async()=>{
 const p=await planFilm({topic:"Марка",brief:"https://example.org\nОбложки\nФото | Иллюстрации\nВыбрать\n+voice\n+song"},async()=>html);
 assert.deepEqual([p.product,p.labels,p.cta,p.voice,p.song],["Обложки",["Фото","Иллюстрации"],"Выбрать",true,true]);
 assert(jobs(compile(p).direction).some(j=>j.id==="voice"));
});
test("offline brief calls no website",async()=>{
 const p=await planFilm({topic:"АИС",brief:"Моушен для студии"},()=>assert.fail("no network"));
 assert(!p.voice&&!p.song&&!p.host);
 assert.deepEqual(compile(p),compile(structuredClone(p)));
});

test("iris opens outwards without outrunning the reveal after the accent",()=>{
 const {scenes}=JSON.parse(readFileSync(new URL("./direction.json",import.meta.url)));
 const {pupil}=scenes.find(s=>s.id==="iris").tracks;
 const opening=pupil.filter(([frame])=>frame>=307);
 assert.equal(opening[0][0],307);
 for(let i=1;i<opening.length;i++)assert.ok(opening[i][1]>opening[i-1][1],"reverse motion");
 // 1920-wide canvas. Check the end of the expansion, not only the first contact.
 for(const [frame,radius] of [[307,280],[310,340],[314,490],[317,650],[320,805]]){
  const key=opening.find(([at])=>at===frame);
  assert.ok(key&&Math.abs(key[1]-radius)<=20,"iris radius at "+frame);
 }
});

test("poster fan unfolds in a stagger without jumping to a full circle",()=>{
 const visible=t=>Array.from({length:12},(_,i)=>AISStage.card("story",t,i).alpha>.5).filter(Boolean).length;
 assert.equal(visible(436),0);
 assert.ok(visible(442)>=7&&visible(442)<=9,"the fan should be two thirds open at 442");
 assert.equal(visible(445),12);
 assert.equal(visible(496),0);
 // The inner edge stays outside the submit disk, even while the poster twists.
 for(let i=0;i<12;i++){
  const pose=t=>AISStage.card("story",t,i);
  const pivot=t=>Math.hypot(pose(t).x,pose(t).y);
  const normal=t=>-pose(t).x*Math.sin(pose(t).angle)+pose(t).y*Math.cos(pose(t).angle);
  const a=pose(450).angle;
  assert.ok(pose(467).angle-a>.3,"each poster must twist independently of the camera");
  for(let f=447;f<=475;f++)assert.ok(normal(f)>175,"poster clips the button");
  assert.ok(pivot(480)>pivot(475)&&pivot(485)>pivot(480),"missing outward release");
  assert.ok(pose(485).angle<pose(475).angle,"missing reverse turn");
 }
});
test("orbit staggers both waves and leaves room around the button",()=>{
 const schedule=pose=>Array.from({length:12},(_,i)=>
  Array.from({length:61},(_,f)=>f+435).find(t=>pose(t,i)));
 const onset=schedule((t,i)=>AISStage.card("story",t,i).alpha>.5);
 const exit=schedule((t,i)=>t>465&&Math.hypot(...["x","y"].map(key=>AISStage.card("story",t,i)[key]))>340);
 assert.equal(onset.length,12);
 for(const rows of [onset,exit]){
  assert.ok(rows.every(Number.isFinite));
  assert.ok(new Set(rows).size>=4,"simultaneous movement");
 }
 const {tracks}=JSON.parse(readFileSync(new URL("./direction.json",import.meta.url))).scenes.find(s=>s.id==="prompt");
 const peak=tracks.spin.reduce((a,b)=>a[1]>b[1]?a:b);
 assert.ok(peak[0]>=469&&peak[0]<=472);
 assert.ok(tracks.spread.at(-1)[1]<3);
});
test("story fan brakes after opening and accelerates away from the button",()=>{
 const {tracks}=JSON.parse(readFileSync(new URL("./direction.json",import.meta.url))).scenes.find(s=>s.id==="prompt");
 const angles=new Map(tracks.spin);
 const speed=(a,b)=>(angles.get(b)-angles.get(a))*180/Math.PI/(b-a);
 assert.ok(speed(440,444)>9,"opening undershoots the 10–13 degree turn");
 assert.ok(speed(455,464)>2&&speed(455,464)<4,"posters keep racing during the reading hold");
 assert.ok(speed(475,479)<-8,"release needs a distinct reverse impulse");
});
test("submit turns ahead of the posters and remains visible through frame 480",()=>{
 const camera=t=>AISStage.camera("story",t,1,0);
 for(const [t,degrees] of [[435,12],[440,130],[444,215],[450,280],[467,360]])
  assert.ok(Math.abs(camera(t).turn*360-degrees)<18,"arrow at "+t);
 const y=t=>540-650*camera(t).lift;
 assert.ok(y(480)>80&&y(480)<180&&y(484)<0);
 assert.ok(y(485)>-55&&y(485)<0,"the upper edge should clip the disk");
 assert.equal(camera(485).submitAlpha,1);
 assert.equal(camera(490).submitAlpha,0);
});
test("the editor dips on the first beat and comes back before the error",()=>{
 const {tracks}=JSON.parse(readFileSync(new URL("./direction.json",import.meta.url))).scenes.find(s=>s.id==="check");
 const center=new Map(tracks.sheetY);
 assert.ok(center.get(563)-center.get(555)>=80,"no visible downward beat");
 assert.ok(Math.abs(center.get(581)-center.get(555))<=10,"editor did not settle");
});
test("repair completes before success, then progress builds a single cube",()=>{
 const at=f=>AISStage.repair(f,["abc null","abc file"]);
 assert.equal(at(548).text,"abc null");
 assert.equal(at(567).failed,false);
 assert.equal(at(580).state,"error");
 for(let f=568;f<613;f++)assert.ok(at(f).failed&&at(f).progress===0);
 assert.equal(at(613).failed,false);
 assert.equal(at(598).state,"editing");
 assert.equal(at(598).progress,0);
 assert.equal(at(598).text.slice(0,4),"abc ");
 assert.equal(at(616).text,"abc file");
 assert.equal(at(616).state,"building");
 assert.equal(at(650).progress,1);
 assert.deepEqual(at(598),at(598));
 for(let f=585;f<650;f++)assert.ok(at(f).progress<=at(f+1).progress);
});
test("a local director accepts other model IDs without accepting executable or missing scene data",async()=>{
 const {prepare}=await import("./film.mjs");
 const score=AISStage.score();
 const prepareWith=data=>prepare({topic:"AIS",brief:"+ais-local\n"+JSON.stringify(data)});
 const result=await prepareWith({model:"offline/compact-3b",score});
 assert.equal(result.client.stageModel,"offline/compact-3b");
 await assert.rejects(prepareWith({model:"../../path",score}));
 await assert.rejects(prepareWith({model:"compact",score:{prompt:"story"}}));
 await assert.rejects(prepareWith({model:"compact",score,command:"run"}));
});

test("Foley uses the actual press and repair frames without leaking into other scenes",async()=>{
 const {sound}=await import("./sound.mjs");
 const board={clock:{press:{contact:433}},frames:968,fps:30,shots:{5:{caption:"Go"}}};
 const keyboard=AISStage.keyboard(board,true);
 assert.deepEqual(keyboard.filter(k=>k.kind==="type").map(k=>k.frame),[376,381]);
 assert.equal(AISStage.typed("Go",380),"G");
 assert.equal(AISStage.typed("Go",381),"Go");
 assert.equal(AISStage.typed("🌳!",376),"🌳");
 assert.equal(AISStage.typed("е́!",376),"е́");
 assert.equal(keyboard.find(k=>k.kind==="press").frame,433);
 assert.equal(keyboard.at(-1).frame,613);
 assert.ok(AISStage.keyboard(board,false).every(k=>k.frame<510));
 const wav=sound({...board,keyboard},true);
 const active=f=>wav.subarray(44+3200*f,44+3200*(f+1)).some(b=>b!==0);
 for(const key of keyboard)assert.ok(active(key.frame));
 assert.equal(active(432),false);
 assert.equal(active(620),false);
 assert.throws(()=>sound({...board,keyboard:[{frame:968,kind:"type"}]},true));
});

test("tile masks open outward and all styles leave before the next section",()=>{
 for(const id of AISStage.ids){
  for(let i=0;i<12;i++){
   const {at,settled,finish}=AISStage.cardWindow(id,i);
   assert.equal(AISStage.card(id,finish,i).alpha,0);
   if(id!=="interface")continue;
   const mask=AISStage.card(id,(at+settled)/2,i).mask;
   assert.equal(mask.width,144);
   assert.equal(mask.x,i%4<2?0:-144);
   assert.equal(AISStage.card(id,settled,i).mask,null);
  }
 }
});

test("six network heads keep their spacing and direction across the lens cut",()=>{
 for(let t=260;t<=277;t++){
  const heads=Array.from({length:6},(_,i)=>AISStage.ring(t,i,.26));
  for(const [i,head] of heads.entries()){
   const prev=AISStage.ring(t-1,i,.26);
   assert.ok(head.phase>prev.phase&&head.phase-prev.phase<.2);
   assert.ok(head.width>=prev.width&&head.length>=prev.length);
   for(const other of heads.slice(i+1))assert.ok(Math.hypot(head.x-other.x,head.y-other.y)>380);
  }
 }
 assert.throws(()=>AISStage.ring(270,6));
});

test("network callouts focus on exactly one pair at each hold",()=>{
 for(const [pair,t] of [176,196,218].entries()){
  for(let i=0;i<6;i++)assert.equal(AISStage.pairFocus(t,i),Math.floor(i/2)===pair?1:0);
 }
 for(let i=0;i<6;i++)assert.equal(AISStage.pairFocus(238,i),0);
});

test("title fragments land on the moving first row and then clear it",()=>{
 for(const title of ["Ваш стиль","Открыть","Go","Слово и ещё одно","Я"]){
  const parts=AISStage.fragments(title);
  assert.ok(parts.length<=3);
  assert.equal(parts.join("").replaceAll(" ",""),title.replaceAll(" ",""));
  for(const [i] of parts.entries()){
   assert.equal(AISStage.transfer(497,i).move,0);
   assert.equal(AISStage.transfer(518,i).fade,0);
   for(let f=498;f<518;f++){
    const a=AISStage.transfer(f,i),b=AISStage.transfer(f+1,i);
    assert.ok(a.move<=b.move&&a.scale>=b.scale&&b.scale>0)
   }
  }
 }
});
import {boundary} from "./boundary.mjs";
test("boundary probe distinguishes a persistent cut from a one-frame flash",()=>{
 const pixels=new Uint8Array(100*12).fill(20);
 pixels.fill(200,600);
 assert.deepEqual(boundary(pixels,100,6),{max:180,flash:0,at:null,blank:null});
 pixels.fill(230,500,505);
 pixels.fill(20,700,705);
 assert.equal(boundary(pixels,100,6).blank,6);
 for(const f of [3,5,6,7,9]){
  pixels.fill(20);
  pixels.fill(200,f*100,f*100+15);
  const result=boundary(pixels,100,6);
  assert.equal(result.at,f);
  assert.equal(result.flash,.15);
  assert.ok(result.max<52);
 }
});
