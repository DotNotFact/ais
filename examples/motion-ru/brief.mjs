// Planning only. Never invoke the renderer or an audio provider here.
import {mkdirSync,readFileSync,writeFileSync} from "node:fs";
import {join} from "node:path";
import {createHash} from "node:crypto";
import "./staging.js";
import "./scenes.js";
import {actionList} from "./actions.mjs";
import {vocalMap} from "./audio-check.mjs";
import {directScenes} from "./director.mjs";
import {requirements} from "./performance.mjs";

const directionNotes={
 "text-between-lines":"Две горизонтали и две засечки в центре. Засечки расходятся с разгоном и торможением. Слова не опережают остановку.",
 "vertical-pair":"Ввести слова по очереди со свечением. Левую направляющую закрепить у начала фразы, правую провести от первого слова к последнему.",
 chevrons:"Левый и правый знаки входят навстречу. Сравнить оптические поля и проверить, что при отскоке знаки не режут текст.",
 "word-group-one":"Первая группа по доле. Развести слова по глубине и оставить свободным центр.",
 "word-group-two":"Ответ первой группе в другом секторе. Проверить пересечения с ещё видимой первой группой.",
 "word-group-three":"Сохранить центр через склейку. На акценте заменить слово и добавить третью группу без скачка масштаба.",
 "word-group-four":"Закрыть фразу четвёртой группой. Освободить путь волне, проверить последний читаемый кадр.",
 "slide-right":"Записать координаты опорного слова до разгона и в конце. Разделить движение объекта и камеры, исключить смену знака скорости.",
 "wave-left-to-right":"Провести видимый гребень слева направо. Передать фазу, амплитуду, скорость и точку контакта через стык.",
 "wave-handoff":"Продолжить траекторию. Линия закрепляется после контакта, подпись отскакивает от точки прибытия.",
 "ring-assembly":"Шесть белых точек продолжают движение с голубым следом. Сверить акцент на каждой паре и непрерывность шести дуг на 268–270.",
 star:"Звезда вырастает из узла кольца. Проверить силуэт между лучами и маской.",
 aperture:"Согласовать центр, радиус и касательную скорость раскрытия с предыдущим кольцом.",
 input:"Проверить фокус, курсор, последовательность ввода, длинную строку и последнюю паузу.",
 hover:"Наведением показать доступность до нажатия. Сохранить контраст подписи.",
 press:"Привязать центр деформации к курсору. Проверить сжатие, отпускание и ответ интерфейса.",
 ripple:"Волна выходит из точки нажатия под текстом. Определить маску, спад и появление результата.",
 editor:"Сверить настоящие обозначения продукта, код и регистр сокращений. Не переводить идентификаторы.",
 trunk:"Рост от основания вдоль касательной. Сужение, изменение кривизны и задержка боковых побегов.",
 branches:"У каждой ветви своя точка роста на уже видимом родителе, толщина, изгиб и задержка.",
 "tree-labels":"После орбиты показать пять групп по шесть подписей. Все слова должны занять места до начала роста ствола.",
 "leaves-and-labels":"Ветки приходят к видимым меткам. Удержать связь слов, цветов и листьев с кроной во время покачивания.",
 signature:"Оставить читаемую выдержку знака и разрешение музыкальной фразы."
};
const techniques={
 staging:"иерархия, оси, поля, порядок слоёв и маски",
 rhythm:"предвосхищение, удар, отдача и покой",
 depth:"дуга, параллакс и вторичное движение",
 continuity:"перенос формы, направления или цвета в соседнюю сцену",
 typography:"кернинг, базовая линия, крайние размеры и время чтения",
 sound:"пауза, синкопа, акцент речи и музыкальное разрешение"
};
const read=name=>JSON.parse(readFileSync(new URL(name,import.meta.url),"utf8"));
const hash=value=>createHash("sha256").update(JSON.stringify(value)).digest("hex");
function opening(client,board){
 const clock=board.sourceClock??board.clock;
 const {lead,terms,particle}=globalThis.filmCopy(client);
 const rows=[[15,120,lead],[20,76,terms[0]],[76,96,terms[1]],[96,120,terms[2]]];
 for(let i=0;i<36;i++)if(i%7!==0)
  rows.push([clock["word-group-"+["one","two","three","four"][i%4]].begin,111,particle(i)]);
 return rows.map(([a,b,label])=>[board.outputFrame?.[a]??a,board.outputFrame?.[b]??b,label]);
}
// The model selects a known id. Explanations and numeric values come from the painter.
const purpose={
 idea:"развести направляющие к первому слову",question:"перевести взгляд на вопрос",
 network:"проследить импульс до узлов",iris:"сохранить читаемость внутри кольца",
 prompt:"показать выбор вокруг кнопки",build:"дать время на чтение строк",
 check:"удержать внимание на исправлении",tree:"связать надписи с ветвями",
 final:"выделить последнее слово"
};
function choices(page,selected,locked){
 const action=purpose[page.id],cards=page.id==="prompt";
 const readable=page.items.some(x=>x.kind==="speech")||["build","check","network"].includes(page.id);
 const alternate=selected!=="story"?"story":readable?"interface":"craft";
 const allowed=cards&&locked?["story"]:AISStage.ids;
 if(!allowed.includes(selected))throw Error("Incompatible staging "+page.id);
 function describe(id){
  const values=AISStage.direct(AISStage.score(id))[page.id];
  const info=AISStage.describe(id);
  const benefits=cards?{
   story:"Круговое движение сохраняет кнопку в центре внимания.",
   craft:"Разнесённые входы позволяют следить за порядком карточек.",
   interface:"Маски раскрывают ровные ряды без вращения текста."
  }:{
   story:"Плавная траектория связывает смену фокуса с соседними сценами.",
   craft:"Более широкий жест подчёркивает момент действия.",
   interface:"Сдержанное смещение оставляет больше внимания надписям."
  };
  return {id,reason:"Задача — "+action+". "+benefits[id],
   parameters:cards?{...AISStage.resolve(id)}:values,
   ...(cards?{example:info}:{})};
 }
 return {allowed,selected:describe(selected),alternative:allowed.includes(alternate)?describe(alternate):null};
}

export function plan({client,direction,board}){
 const {scenes,project,audio}=direction;
 const speech=client.sung?read("audio-production/narration-sung-cut.json"):client.studio?read("narration-ais.json"):[];
 const singing=client.sung?vocalMap(client.wav?.song):[];
 const pages=scenes.map((s,i)=>{
  const items=[];
  function add(id,kind,goal,start=s.start,end=s.end,extra={}){
   items.push({id,kind,goal,start,end,...extra});
  }
  function words(channel,rows){
   rows.forEach(([a,b,line],row)=>{
    if(a>=s.end||b<=s.start)return;
    line.trim().split(/\s+/u).forEach((word,n)=>add(channel+"."+row+"."+n,channel,word,Math.max(a,s.start),Math.min(b,s.end)));
   });
  }
  const {labels,genealogy,editorLines,stages}=globalThis.filmCopy(client);
  const title=client.reference?(client.studio?"AIS / Очередь рендера":"Сборка сцены"):client.brand;
  const code=[title,...editorLines(0),...(i===6&&client.reference?[editorLines(1)[9]]:[])];
  const lines=[[],[],labels,[client.studio?"В одной студии":"Всё связано."],
   [board.shots[4].caption,board.shots[5].caption,client.studio?"Ваш стиль":client.reference?"За секунды":client.cta],
   code,code,genealogy,[client.reference?(client.studio?"От идеи до":"Место для"):"",...stages,client.brand]];
  words("copy",i<2?opening(client,board):lines[i].filter(Boolean).map(line=>[s.start,s.end,line]));
  words("speech",speech.map(x=>[x.start,x.end,x.text]));
  for(const [n,note] of singing.entries()){
   const a=Math.round(note.start*project.fps),b=Math.round(note.end*project.fps);
   if(a<s.end&&b>s.start)add("vocal."+n,"vocal",note.syllable,Math.max(a,s.start),Math.min(b,s.end),{basis:note.basis,midi:note.midi,accent:note.accent});
  }
  for(const event of actionList(s)){
   const a=board.clock[event.object];
   const goal=directionNotes[a.object]??(a.object.startsWith("node-")?"Зафиксировать линию и раскрыть подпись после прихода импульса.":s.evidence.criterion);
   add(a.object,"action",goal,a.begin,a.end,{contact:a.contact,samples:a.proof,beat:a.beat??"unmeasured"});
  }
  for(const layer of s.layers)add(layer.id,"layer",layer.asset,s.start,s.end,{layer});
  for(const t of s.lightHits??[])add("lighting."+t,"lighting","Сохранить контакт света и проверить читаемость по обе стороны перехода.",t-1,t+2,{contact:t,samples:[t-1,t,t+1]});
  for(const [id,goal] of Object.entries(techniques))add("technique."+id,"technique",goal);
  add("inventory","audit","Сверить все слова и знаки с изображением и речью. Добавить пропущенные в источник и пересобрать бриф.");
  const next=scenes[i+1];
  if(next)add("join","join",s.transition.purpose,s.end-1,next.start+1,{to:next.id});
  if(new Set(items.map(x=>x.id)).size!==items.length)throw Error("Duplicate item "+s.id);
  for(const [name,source] of Object.entries(s.tracks??{})){
   const preset=AISStage.resolve(client.staging?.prompt??client.stage);
   const keys=source.map(([frame,v])=>[frame,name==="spin"?v*preset.angle:name==="spread"?1+(v-1)*preset.zoom:v]);
   const first=keys[0][0],last=keys.at(-1)[0];
   add("track."+name,"camera","Проверить ключевые позы, направление, читаемость и инерцию между ними.",first,last+1,{keys,samples:keys.map(k=>k[0])});
  }
  const checks=requirements(s,board,{labels,genealogy});
  return {id:s.id,start:s.start,end:s.end,intent:s.intent,focus:s.focus,geometry:s.geometry,cue:s.cue,motion:s.motion,requirements:checks,items};
 });
 const sound={keyboard:AISStage.keyboard(board,client.reference),requested:client.studio?"original-vocal-song":"score",plannedBpm:audio.bpm,
  tempoConflict:client.tempoConflict===true,bass:client.bass??null,
  tempoDecision:client.tempoDecision??null,
  source:client.local?"ACE-Step 1.5 Turbo":client.studio&&!client.sung?"arrange.py":client.song?"external":"score.mjs",
  sourceBpm:client.studio&&!client.sung?108:client.song?null:audio.bpm,
  engines:client.local?["Qwen3-TTS-12Hz-1.7B-VoiceDesign","ACE-Step 1.5 Turbo"]:[],
  wav:client.wav??{},
  voice:client.local?"Qwen3 VoiceDesign":client.studio&&!client.sung?"Windows speech":client.voice?"external":"off"};
 const directing=directScenes(pages);
 const sources=["director.mjs","performance.mjs","inspect-actions.mjs","sound.mjs","audio-check.mjs","staging.js","geometry.js","actions.mjs","beat-clock.mjs","audio-production/beat_report.py","scenes.js","composition.jsx","arrange.py","ais-voice.ps1","score.mjs","film.mjs","brief.mjs"].map(name=>readFileSync(new URL(name,import.meta.url),"utf8"));
 for(const page of pages){
  page.staging=client?.staging?.[page.id]??client?.stage??"story";
  page.options=choices(page,page.staging,client.local);
 }
 return {project,sound,pages,directing,revision:hash({direction,sound,pages,board,client,sources})};
}
export function issues(plan,answers={},metrics=null,planning=false){
 const errors=[];
 if(answers.revision!==plan.revision)errors.push("missing or stale revision");
 if(!planning&&(!/^[a-f0-9]{64}$/.test(metrics?.referenceSha256)||metrics.referenceSha256===metrics.previewSha256||
    answers.referenceSha256!==metrics.referenceSha256||answers.crop===undefined||
    JSON.stringify(answers.crop)!==JSON.stringify(metrics.crop)))errors.push("unverified reference or crop");
 const {sound}=plan;
 const measured=sound.sourceBpm??answers.audio?.measuredBpm??sound.tempoDecision?.bpm;
 if(measured!==sound.plannedBpm)errors.push("tempo unverified or mismatched");
 if(sound.tempoConflict&&(!answers.audio?.tempoReview?.trim?.()||answers.audio.tempoReview.trim().length<15))
  errors.push("audio/tempoReview");
 if(!planning)for(const name of ["song","voice"]){
  if(((name==="voice"?sound.voice:sound.source)==="external"||sound.wav?.[name])&&
     (!/^[a-f0-9]{64}$/.test(sound.wav[name])||answers.audio?.[name+"Sha256"]!==sound.wav[name]))errors.push("audio/"+name+" identity");
 }
 if(sound.requested==="original-vocal-song"&&answers.audio?.vocalApproved!==true)errors.push("vocal audition missing");
 if(sound.requested==="original-vocal-song"&&sound.source==="arrange.py")errors.push("instrumental instead of song");
 if(sound.voice==="Windows speech")errors.push("scratch voice");
 const filled=v=>typeof v==="string"&&v.trim().length>=5&&!/^(todo|tbd|потом|\.\.\.)/i.test(v.trim());
 for(const key of ["musicRights","musicReview","beatMap",...(planning?[]:["mixReview"]),...(sound.voice==="off"?[]:["voiceModel","voiceRights","voiceAudition","wordAlignment"])])
  if(!filled(answers.audio?.[key]))errors.push("audio/"+key);
 for(const page of plan.pages)for(const item of page.items){
  const key=page.id+"/"+item.id,r=answers.items?.[key];
  if(r?.decision==="omit"&&item.kind==="technique"&&["reason","alternative","approvedBy"].every(k=>filled(r[k])))continue;
  if(r?.decision!=="implement"||(!planning&&!filled(r.proof))||!filled(r.direction)){errors.push(key);continue}
  const {start,contact,end}=r;
  if(![start,contact,end].every(Number.isSafeInteger)||start<item.start||end>item.end||start>contact||contact>=end||
    (item.kind==="action"&&(start!==item.start||contact!==item.contact||end!==item.end))||
    (item.kind==="join"&&(start!==item.start||end!==item.end)))errors.push(key+"/timing");
  for(const field of fields[item.kind]??[])if(!filled(r[field]))errors.push(key+"/"+field);
 }
 if(planning)return errors;
 if(!metrics||metrics.status!=="VISUAL_REVIEW")errors.push("comparison/"+(metrics?.status??"missing"));
 if(metrics?.skip!==0||!Array.isArray(metrics?.frames)||metrics.frames.length!==plan.project.frames||
    !metrics.frames.every(row=>Array.isArray(row)&&row.length===4&&row.every(Number.isFinite))||
    metrics.fps!==plan.project.fps||metrics.scenes?.length!==plan.pages.length)errors.push("incomplete coverage");
 for(const [i,p] of plan.pages.entries()){
  const m=metrics?.scenes?.[i];
  if(m?.id!==p.id||m.start!==p.start||m.end!==p.end||!Array.isArray(m.flags)||m.flags.length||m.regressions?.length)errors.push(p.id+"/comparison");
 }
 return errors;
}
const fields={action:["entry","settle","exit","curve","sync"],copy:["anchor","clearance","readability"],speech:["stress","pronunciation"],layer:["mask","bounds","entry","exit"],join:["outgoing","incoming"]};
export function writePlan(dir,plan){
 const path=join(dir,"brief");
 mkdirSync(path,{recursive:true});
 const save=(file,data)=>writeFileSync(join(path,file+".json"),JSON.stringify(data,null,2)+"\n");
 const {pages,directing,...header}=plan;
 const md=value=>String(value??"").replace(/[\r\n]/g," ").replace(/[<>|\[\]\\`]/g," ");
 const source=["# План ролика","",md(plan.project.message),"","Версия `"+plan.revision+"`","",
  "Секции перечислены в порядке монтажа. Правая граница интервала исключена. Факты приёмки записываются в answers.json.",""];
 save("director",directing);
 const items={};
 for(const [i,page] of pages.entries()){
  save(String(i+1).padStart(2,"0")+"-"+page.id,{...page,directing:directing.scenes[i]});
  const file=String(i+1).padStart(2,"0")+"-"+page.id+".md";
  source.push("- ["+md(page.focus)+"]("+file+") · "+page.start+"–"+(page.end-1));
  const lines=["# "+md(page.focus),"",md(page.intent),"","Постановка — "+md(page.staging)+".","",
   "Вход — "+md(pages[i-1]?.focus??"старт")+". Выход — "+md(pages[i+1]?.focus??"конец")+".","",
   "| Элемент | Кадры | Контроль | Задача |","|---|---|---|---|"];
  for(const x of page.items)lines.push("| "+md(x.id)+" | "+x.start+"–"+(x.end-1)+" | "+md(x.samples?.join(", ")??x.contact??"просмотр")+" | "+md(x.goal)+" |");
  const {selected,alternative}=page.options;
  lines.push("","## Выбор движения","",md(selected.reason),
   alternative?"Ещё один вариант — "+md(alternative.id)+". "+md(alternative.reason):"В этом режиме требуется орбита.");
  if(selected.example)lines.push("",md(selected.example.phrase));
  if(page.id==="prompt"){
   lines.push("","## Карточки","",
    "Границы движения в выходных кадрах. Дробные значения задают интерполяцию. Видимость дополнительно ограничена маской и краями экрана.",
    "","| Карточка | Вход | Завершение входа | Начало выхода | Конец движения |","|---|---|---|---|---|");
   if(page.staging==="story")lines.splice(-2,0,
    "Опора у внутренней кромки. На 442 раскрыто около двух третей веера, к 445 видны все 12 карточек. На 467 проверить просвет у кнопки и разворот постеров. На 475–485 угол идёт обратно, центры расходятся наружу.","");
   for(let j=0;j<12;j++){
    const {at,settled,leave,finish}=AISStage.cardWindow(page.staging,j);
    lines.push("| card"+j+" | "+[at,settled,leave,finish].map(t=>t.toFixed(2)).join(" | ")+" |");
   }
  }
  if(page.id==="network"||page.id==="iris")lines.push("","На 268–270 проверить шесть дуг. Каждая голова сохраняет направление и оставляет синий след.");
  if(page.id==="prompt"||page.id==="build")lines.push("","На 477–490 заголовок поднимается по буквам. На 489–498 он расходится на розовые блоки. С 498 по 518 они уменьшаются и растворяются у первой строки редактора. Не перекрыть набор текста.");
  const keys=plan.sound.keyboard.filter(k=>k.frame>=page.start&&k.frame<page.end);
  if(keys.length)lines.push("","## Синхронизация клавиш","",...keys.map(k=>"- "+k.frame+" · "+k.kind));
  const actions=directing.scenes[i].actions;
  if(page.requirements.length)lines.push("","## Проверка по кадрам","",
   ...page.requirements.map(r=>"- "+r.start+"–"+(r.end-1)+" · "+md(r.goal)));
  lines.push("","## Контакты и проверка движения","");
  const timing={bass:"бас",attack:"атака между долями",offbeat:"расчётная полудоля",projected:"прогноз",free:"свободно",voice:"голос",unmeasured:"без замера"};
  for(const a of actions){
   const item=page.items.find(x=>x.kind==="action"&&x.id===a.id);
   lines.push("- "+md(a.id)+" · "+a.start+" → "+a.contact+" → "+(a.end-1)+" · "+(timing[item.beat]??"без замера")+" · "+md(a.instruction));
  }
  if(page.id==="network")lines.push("- Общий приход шести линий в кадре "+pages[i].items.find(x=>x.id==="node-0").contact+". Прозрачные иконки раскрываются по горизонтали. Подписи приходят следом.");
  if(page.id==="check"&&keys.some(k=>k.kind==="repair"))lines.push("- До исправления видна ошибка. Символы сменяются с подсветкой. Только после последнего символа крестик сменяется галочкой и запускается сборка. Проверить кадры 585, 612, 613, 650.");
  writeFileSync(join(path,file),lines.join("\n")+"\n");
  for(const x of page.items)items[page.id+"/"+x.id]={decision:"implement",direction:"",start:x.start,contact:x.contact??x.start,end:x.end,proof:"",
   ...Object.fromEntries((fields[x.kind]??[]).map(k=>[k,""]))};
 }
 writeFileSync(join(path,"README.md"),source.join("\n")+"\n");
 save("index",{...header,status:"UNREVIEWED",scenes:pages.map(p=>p.id),blockers:issues(plan).filter(x=>!Object.hasOwn(items,x))});
 save("answers.template",{revision:plan.revision,referenceSha256:"",previewSha256:"",crop:null,
  audio:{musicRights:"",musicReview:"",beatMap:"",tempoReview:"",mixReview:"",voiceModel:"",voiceRights:"",voiceAudition:"",wordAlignment:"",measuredBpm:null,songSha256:"",voiceSha256:"",vocalApproved:false},items});
}
