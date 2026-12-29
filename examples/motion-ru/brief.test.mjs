import test from "node:test";
import assert from "node:assert/strict";
import {prepare,compile} from "./film.mjs";
import {plan,issues} from "./brief.mjs";
import {checkEvidence,evidenceHash} from "./release.mjs";
const studio=await prepare({topic:"AIS",brief:"+ais"});
const ad=plan(studio);
import {assess,patternPrompt,detectPattern} from "./patterns.mjs";
test("five additional narratives fit the three supported layouts and all cuts",async()=>{
 for(const [id,stage,topic,roles] of [
  ["lesson","story","Урок рисунка",{subject:"Линия",concept:"Объём",example:"Куб",practice:"Штрих",check:"Свет",skill:"Эскиз"}],
  ["event","story","Анонс джаза",{occasion:"Концерт",venue:"Сцена",opening:"Соло",highlight:"Дуэт",finale:"Джем",access:"Билеты"}],
  ["menu","craft","Меню кафе",{base:"Тыква",flavor:"Имбирь",texture:"Крем",accent:"Семечки",serving:"Чаша",dish:"Суп"}],
  ["comparison","interface","Сравни велосипеды",{first:"Городской",second:"Горный",criterion:"Колёса",contrast:"Покрышки",tradeoff:"Вес",choice:"Трасса"}],
  ["service","interface","Услуга ремонта часов",{need:"Поломка",request:"Запись",consult:"Диагностика",work:"Ремонт",review:"Проверка",delivery:"Выдача"}]
 ]){
  assert.equal(detectPattern(topic),id);
  assert.equal(patternPrompt(topic).split(" — {").length,2);
  const props=await fromModel({product:topic,cta:"Посмотреть",roles});
  assert.deepEqual(assess(topic,roles,props.client),{ok:true,pattern:id,issues:[]});
  assert.deepEqual(props.client.labels,Object.values(roles));
  const pages=plan(props).pages;
  assert.equal(pages.length,9);
  assert.ok(pages.every(p=>p.staging===stage));
  for(const [i,page] of pages.slice(0,-1).entries()){
   assert.equal(page.end,pages[i+1].start);
   assert.ok(page.items.some(x=>x.kind==="join"&&x.to===pages[i+1].id&&x.start===page.end-1&&x.end===page.end+1));
  }
 }
 assert.equal(detectPattern("Урок керамики"),null);
});
test("structurally correct but weak copy fails independent quality checks",()=>{
 const roles={material:"Глина",tool:"Круг",shape:"Форма",detail:"Роспись",finish:"Обжиг",result:"Ваза"};
 const good={product:"Глиняная ваза",labels:Object.values(roles),cta:"Посмотреть"};
 for(const [topic,delta,reason] of [
  ["Ваза",{cta:"Красиво"},/глагола/],["Ваза",{product:"!!!"},/заголовок/],
  ["Ваза",{product:"Ваза за 5 минут"},/числа/],["Ваза",{cta:"Забрать бесплатно"},/обещания/],
  ["Полет на Луну",{},/предмет/],["Меню кафе",{},/схема/],
  ["Ваза",{labels:["Глина","Глина!","Круг","Форма","Узор","Ваза"]},/повторы/],
  ["Ваза",{labels:["материал","инструмент","формирование","деталь","обработка","предмет"]},/описания/]
 ]){
  const report=assess(topic,roles,{...good,...delta});
  assert.equal(report.ok,false);
  assert.match(report.issues.join(" "),reason);
 }
});
const fromModel=recipe=>prepare({topic:"Демо",brief:"+recipe\n"+JSON.stringify(recipe)});
test("named roles determine the order and staging regardless of model key order",async()=>{
 for(const [stage,roles] of Object.entries({
  craft:{material:"Глина",tool:"Круг",shape:"Форма",detail:"Роспись",finish:"Обжиг",result:"Ваза"},
  interface:{open:"Плеер",find:"Поиск",select:"Эпизод",action:"Старт",control:"Пауза",result:"Прослушано"},
  story:{start:"Вход",path:"Аллея",focus:"Фонтан",turn:"Мост",view:"Пруд",arrival:"Выход"}
 })){
  const copy={product:"Знакомство",cta:"Посмотреть"};
  const props=await fromModel({...copy,roles:Object.fromEntries(Object.entries(roles).reverse())});
  const explicit=await fromModel({...copy,stage,labels:Object.values(roles)});
  assert.deepEqual(props.client,explicit.client);
  const spec=plan(props);
  assert.equal(spec.revision,plan(explicit).revision);
  assert.equal(spec.pages.length,9);
  assert.equal(spec.pages.flatMap(p=>p.items.filter(x=>x.kind==="join")).length,8);
  assert.ok(spec.pages.every(p=>p.staging===stage));
 }
});
test("model roles cannot omit a step, mix patterns or inject a directive",async()=>{
 const roles={material:"Глина",tool:"Круг",shape:"Форма",detail:"Роспись",finish:"Обжиг",result:"Ваза"};
 const base={product:"Ваза",cta:"Выбрать",roles};
 for(const change of [{tool:undefined},{tool:undefined,path:"Путь"},{extra:"Текст"},{result:"+voice"},{result:"Глина"},{tool:"https://x.ru"}])
  await assert.rejects(fromModel({...base,roles:{...roles,...change}}),/recipe:/);
 for(const extra of [{stage:"interface"},{voice:true},{staging:{}},{labels:[]}])
  await assert.rejects(fromModel({...base,...extra}),/recipe:/);
});
test("compact copy cannot silently drop or duplicate labels",async()=>{
 for(const list of ["А, Б, В","А, Б, В, Г, Д, Е, Ж","А, Б, В, Г, Д, а","А, Б, В, Г, Д, Очень длинная подпись"])
  await assert.rejects(prepare({topic:"Клуб",brief:"Выбор: "+list+" → Войти"}),/шесть разных/);
});
test("one-line campaign carries its list and call to action into the storyboard",async()=>{
 const labels=["Кофе","Чай","Какао","Соки","Вода","Молоко"];
 const brief="Меню на утро: "+labels.join(", ")+" → Выбрать напиток";
 const props=await prepare({topic:"Утро",brief});
 const {client,board,direction}=props;
 const pages=plan(props).pages;
 assert.equal(pages.length,9);
 for(const [i,page] of pages.slice(0,-1).entries()){
  const next=pages[i+1];
  assert.equal(page.end,next.start);
  const join=page.items.find(item=>item.kind==="join");
  assert.deepEqual([join.start,join.end,join.to],[page.end-1,next.start+1,next.id]);
 }
 assert.deepEqual(client.nodes,labels);
 assert.equal(direction.scenes[2].focus,labels.join(", "));
 assert.deepEqual([4,5,8].map(i=>board.shots[i].caption),["Меню на утро","Выбрать напиток","Утро"]);
 assert.deepEqual((await prepare({topic:"Утро",brief:"Меню на утро\n"+labels.join("|")+"\nВыбрать напиток"})).board,board);
});
test("ordinary titles and explicit multiline overrides retain their meaning",async()=>{
 const title="Встреча в 12:30, зал 2";
 assert.equal((await prepare({topic:"Клуб",brief:title})).client.product,title);
 const {client}=await prepare({topic:"Клуб",brief:"План: утро, день, вечер\nЗал|Парк\nВойти"});
 assert.deepEqual(client.labels,["Зал","Парк"]);
 assert.equal(client.product,"План: утро, день, вечер");
});
test("queue and offline review agree, each item has one stable id",()=>{
 assert.equal(plan(compile(structuredClone(studio.client))).revision,ad.revision);
 for(const p of ad.pages)assert.equal(new Set(p.items.map(i=>i.id)).size,p.items.length);
 assert.equal(ad.pages[7].items.filter(i=>i.kind==="copy").length,30);
 assert.ok(ad.pages[5].items.some(i=>i.goal==="renderMedia({"));
 assert.ok(ad.pages[1].items.some(i=>i.goal==="дублей"&&i.start===96));
 assert.ok(ad.pages[1].items.some(i=>i.goal==="Дублей."&&i.kind==="speech"));
 assert.ok(ad.pages[0].items.some(i=>i.kind==="join"&&i.end===76));
});
test("studio scratch track cannot satisfy requested production sound",()=>{
 const e=issues(ad);
 for(const msg of ["scratch voice","instrumental instead of song","tempo unverified or mismatched"])assert.ok(e.includes(msg));
});
function fixture(){
 const p=plan(compile({brand:"Brand",labels:["One","Two","Three"],product:"Paper",cta:"Buy now",seed:2,accent:"#123456"}));
 const m={status:"VISUAL_REVIEW",referenceSha256:"b".repeat(64),previewSha256:"a".repeat(64),crop:null,skip:0,fps:30,
  frames:Array.from({length:968},()=>[1,2,3,4]),scenes:p.pages.map(({id,start,end})=>({id,start,end,flags:[]}))};
 const a={revision:p.revision,referenceSha256:m.referenceSha256,crop:null,audio:{musicRights:"license",musicReview:"listen",beatMap:"beats",mixReview:"levels"},items:{}};
 for(const page of p.pages)for(const x of page.items){
  const key=page.id+"/"+x.id;
  const r={decision:"implement",start:x.start,contact:x.contact??x.start,end:x.end};
  for(const field of "direction proof entry settle exit curve sync anchor clearance readability mask bounds outgoing incoming".split(" "))r[field]=field+" "+key;
  a.items[key]=r;
 }
 const props=compile({brand:"Brand",labels:["One","Two","Three"],product:"Paper",cta:"Buy now",seed:2,accent:"#123456"});
 return {p,a,m,props};
}
test("release requires rights, independent review and unchanged evidence",()=>{
 const {p,a,m,props}=fixture();
 const previewSha256=m.previewSha256;
 const job={status:"preview",revision:p.revision};
 const g={revision:p.revision,previewSha256,rows:p.pages.flatMap(s=>Array.from({length:s.end-s.start},(_,i)=>({
  frame:s.start+i,scene:s.id,masks:[],issues:[],labels:[{text:"Label",alpha:1,protected:true,box:[100,100,200,130]}],
  motion:Object.fromEntries(Object.entries(s.motion??{}).map(([id,spec])=>[id,{parent:spec.parent??null,matrix:[1,0,0,1,spec.parent?2*i:i,540],radius:0,alpha:1}]))
 })))};
 for(const page of p.pages)for(const rule of page.requirements){
  for(let f=rule.start;f<rule.end;f++){
   const row=g.rows[f];
   if(rule.kind==="labels")row.labels=rule.words.map(text=>({...row.labels[0],text}));
   if(rule.kind==="turn"){
    const theta=2*Math.PI*(f-rule.start)/(rule.end-rule.start-1);
    const c=Math.cos(theta),s=Math.sin(theta);
    row.motion.submit.matrix=[c,s,-s,c,960,540];
   }
  }
 }
 a.previewSha256=previewSha256;
 const verify=()=>checkEvidence(props,job,a,m,g,previewSha256);
 assert.throws(verify,/rights review/);
 a.clearance={approved:true,evidence:"license registry",approver:"producer",assets:
  ["visual","font","music","effects"].map(kind=>({kind,source:"fixture",license:"test",evidence:"test",commercial:true}))};
 assert.throws(verify,/REWORK/);
 a.review={author:"editor",reviewer:"editor",decision:"APPROVED",evidence:"review log",previewSha256,revision:p.revision,evidenceSha256:evidenceHash(job,a,m,g)};
 assert.throws(verify,/REWORK/);
 a.review.reviewer="reviewer";
 assert.equal(verify().frames,968);
 m.crop=a.crop=[10,20,0,0];
 assert.throws(verify,/пакет/);
});
test("a complete fixture is eligible for human review, never automatic release",()=>{
 const {p,a,m}=fixture();
 assert.deepEqual(issues(p,a,m),[]);
 const draft=structuredClone(a);
 delete draft.items["idea/vertical-pair"].proof;
 assert.deepEqual(issues(p,draft,null,true),[]);
 assert.ok(issues(p,draft,m).includes("idea/vertical-pair"));
 delete draft.items["idea/vertical-pair"].curve;
 assert.ok(issues(p,draft,null,true).includes("idea/vertical-pair/curve"));
 for(const patch of [{status:"REWORK"},{skip:40},{frames:[]},{referenceSha256:m.previewSha256},{crop:[1,2,3,4]}])
  assert.ok(issues(p,a,{...m,...patch}).length);
 m.scenes[1].regressions=["direction"];
 assert.ok(issues(p,a,m).includes("question/comparison"));
});
test("deletion, timing changes and unsupported waivers cannot hide missing work",()=>{
 const {p,a,m}=fixture();
 delete a.items["idea/copy.0.0"];
 a.items["question/slide-right"].contact++;
 const waiver={decision:"omit",reason:"visual noise",alternative:"use pause",approvedBy:"producer"};
 a.items["idea/vertical-pair"]=waiver;
 a.items["idea/technique.depth"]=waiver;
 assert.deepEqual(issues(p,a,m),["idea/copy.0.0","idea/vertical-pair","question/slide-right/timing"]);
});

test("section Markdown carries stagger, keyboard contacts and correction order",async t=>{
 const {writePlan}=await import("./brief.mjs");
 const {mkdtempSync,readFileSync,rmSync}=await import("node:fs");
 const {tmpdir}=await import("node:os");
 const {join}=await import("node:path");
 const root=mkdtempSync(join(tmpdir(),"ais-sections-"));
 t.after(()=>rmSync(root,{recursive:true,force:true}));
 const section=name=>readFileSync(join(root,"brief",name+".md"),"utf8");
 for(const preset of AISStage.ids){
  const client={...studio.client,staging:AISStage.score(preset)};
  const brief=plan(compile(client));
  writePlan(root,brief);
  const prompt=section("05-prompt");
  const rows=prompt.split("\n").filter(x=>/^\| card\d+ \|/.test(x));
  assert.equal(rows.length,12);
  for(const [j,row] of rows.entries()){
   const [start,settled,leave,finish]=row.split("|").slice(2,6).map(Number);
   assert.ok(start<settled&&settled<leave&&leave<finish);
   assert.equal(AISStage.card(preset,start,j).alpha,0);
   assert.equal(AISStage.card(preset,settled,j).alpha,1);
   if(j)assert.ok(start>Number(rows[j-1].split("|")[2]));
  }
  assert.ok(prompt.includes(brief.sound.keyboard.find(k=>k.kind==="press").frame+" · press"));
  const repairs=brief.sound.keyboard.filter(k=>k.kind==="repair");
  assert.ok(repairs.length);
  for(const k of repairs)assert.ok(section("07-check").includes(k.frame+" · repair"));
  assert.match(section("07-check"),/613 · accept/);
 }
});

test("motion choices describe executed parameters without changing neighbours",async()=>{
 const recipe={product:"Плеер",labels:["Книги","Главы","Пауза","Темп","Поиск","Звук"],cta:"Слушать"};
 const book=async prompt=>plan(await prepare({topic:"Чтение",brief:"+recipe "+JSON.stringify({
  ...recipe,staging:{...AISStage.score(),prompt}})}));
 const a=await book("story"),b=await book("interface");
 for(const [i,page] of b.pages.entries()){
  const {allowed,selected,alternative}=page.options;
  assert.ok(allowed.includes(alternative.id));
  assert.notEqual(selected.id,alternative.id);
  if(page.id!=="prompt")assert.deepEqual(page,a.pages[i]);
  else{
   assert.equal(selected.parameters.layout,"tiles");
   assert.match(selected.reason,/Маски/);
   assert.equal(alternative.parameters.layout,"orbit");
  }
 }
 const local=plan(await prepare({topic:"AIS",brief:"+ais-local"}));
 assert.equal(local.pages[4].options.alternative,null);
 assert.deepEqual(local.pages[4].options.allowed,["story"]);
});
