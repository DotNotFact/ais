// Offline by default. Only --enqueue posts the source to the local AIS queue.
import {readFileSync,mkdirSync,writeFileSync} from "node:fs";
import {join} from "node:path";
import {pathToFileURL} from "node:url";

const profiles={
 photo:{surface:"Форма, материал, следы использования",light:"Свет, блики, контактная тень",optics:"Фокус, объектив и глубина резкости"},
 video:{continuity:"Идентичность и направление между планами",camera:"Оптика, движение и точка остановки",beats:"Появление, акцент, выдержка, уход"},
 mesh:{scale:"Единицы, оси, размер и опора",geometry:"Силуэт, сетка, нормали и стыки",surface:"UV, материалы, проверка оборотной стороны"},
 voice:{identity:"Тембр, язык, согласие и права",delivery:"Дикция, ударения и дыхание",mix:"Уровень, шум, паузы и стык"},
 music:{form:"Тема, развитие и финал",tempo:"Темп, размер и акценты",mix:"Баланс, динамика и запас под речь"}
};
const record=v=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const text=v=>typeof v==="string"&&Array.from(v.trim()).length>=2&&!/[\p{Cc}<>]/u.test(v)&&!/^([?—-]+|todo|tbd|потом)$/i.test(v.trim());
const safe=s=>s.replace(/[\[\]|`*_\\]/g," ");
const finite=a=>Array.isArray(a)&&a.every(Number.isFinite);
const assert=(ok,path)=>{if(!ok)throw Error("REWORK "+path)};
// Camera projection only. Never interpolate user-supplied strings into SVG.
function projectionLayout(objects,joins,output){
 const match=/\b(\d{1,4})\s*[:×]\s*(\d{1,4})\b/u.exec(output);
 const ratio=match?Number(match[1])/Number(match[2]):1;
 const aspect=ratio>=.25&&ratio<=4?ratio:1;
 const w=Math.round(960*Math.min(1,aspect)),h=Math.round(960/Math.max(1,aspect));
 const svg=['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 '+w+' '+h+'">',
  '<title>План кадра по номерам объектов</title>',
  '<rect width="100%" height="100%" fill="#f3f5f8"/>'];
 for(let i=1;i<10;i++)svg.push('<path d="M'+w*i/10+' 0v'+h+' M0 '+h*i/10+'h'+w+'" stroke="#dce1ea"/>');
 const shade=(key,[l,t,r,b],color)=>svg.push('<rect '+key+' x="'+l*w+'" y="'+t*h+
  '" width="'+(r-l)*w+'" height="'+(b-t)*h+'" stroke="'+color+'" stroke-width="2" fill="'+color+'" fill-opacity=".12"/>');
 const markers=[];
 for(const [i,{box}] of objects.entries()){
  const x=Math.min(w-20,box[0]*w+20),y=Math.min(h-20,box[1]*h+20);
  const color=["#184db5","#047464","#71409a","#aa4528"][i%4];
  shade('data-object="'+(i+1)+'"',box,color);
  markers.push('<g transform="translate('+x+' '+y+')"><circle r="16" fill="'+color+
   '"/><text y="5" font-family="sans-serif" font-size="15" font-weight="bold" text-anchor="middle" fill="#fff">'+(i+1)+'</text></g>');
 }
 for(const {a,b} of joins){
  const u=objects[a-1].box,v=objects[b-1].box;
  shade('data-join="'+a+'-'+b+'"',[Math.max(u[0],v[0]),Math.max(u[1],v[1]),Math.min(u[2],v[2]),Math.min(u[3],v[3])],"#df6810")
 }
 return [...svg,...markers,"</svg>",""].join("\n");
}
// Use source indices, even when the cards arrive out of chronological order.
function timeline(objects,joins){
 const cuts=[...new Set([0,...objects.flatMap(o=>o.time)])].sort((a,b)=>a-b);
 const lines=["","## Стыки по номерам карточек","",
  "| Секунды | Вход | Продолжение | Выход в начале интервала | Совмещения |",
  "|---|---|---|---|---|"];
 const show=ids=>ids.join(", ")||"—";
 for(const [i,t] of cuts.entries()){
  const enter=[],hold=[],exit=[],active=new Set();
  for(const [j,{time:[a,b]}] of objects.entries()){
   if(b===t)exit.push(j+1);
   if(a<=t&&t<b){
    active.add(j+1);
    (a===t?enter:hold).push(j+1);
   }
  }
  if(i===cuts.length-1){
   lines.push("","На отметке "+t+" с уходят "+show(exit)+".");
   break;
  }
  const pairs=joins.filter(({a,b})=>active.has(a)&&active.has(b)).map(({a,b})=>a+"/"+b);
  lines.push("| "+t+"…"+cuts[i+1]+" | "+[enter,hold,exit,pairs].map(show).join(" | ")+" |");
 }
 return lines;
}
export function mediaBrief(input){
 assert(record(input),"brief");
 const {kind,goal,output,objects,joins=[]}=input;
 assert(typeof kind==="string"&&Object.hasOwn(profiles,kind)&&text(goal)&&text(output),"kind/goal/output");
 assert(Array.isArray(objects)&&objects.length&&objects.length<=100,"objects");
 const visual=["photo","video","mesh"].includes(kind),timed=["video","voice","music"].includes(kind);
 const docs={},names=new Set(),roles=new Set(),boxes=[],links=new Map();
 const main=["# "+safe(goal),"",kind+" · "+safe(output),"","Статус — план. Проверить результат по каждой зоне.",""];
 const layout=["# Расстановка и интервалы",""];
 if(visual)layout.push("Координаты от 0 до 1 в проекции камеры.","");
 if(timed)layout.push("Время в секундах, конец интервала исключён.","");
 if(kind==="mesh")layout.push("Проекция показывает только прямоугольники. Проверьте глубину, нормали и стыки в самой модели с двух сторон.","");
 assert(Array.isArray(joins),"joins");
 for(const link of joins){
  assert(record(link),"joins");
  const {a,b,reason}=link;
  assert(Number.isInteger(a)&&Number.isInteger(b)&&a>=1&&a<b&&b<=objects.length&&text(reason)&&!links.has(a+"/"+b),"joins");
  links.set(a+"/"+b,safe(reason))
 }
 for(const [i,o] of objects.entries()){
  const id=i+1,file=String(id).padStart(3,"0")+".md";
  assert(record(o),id+"/object");
  for(const [key,set] of [["name",names],["role",roles]]){
   assert(text(o[key]),id+"/"+key);
   const value=o[key].trim().replace(/\s+/g," ").toLowerCase();
   assert(!set.has(value),id+"/duplicate "+key);set.add(value);
  }
  const page=["# "+id+" · "+safe(o.name),"",safe(o.role),""];
  for(const [key,label] of Object.entries(profiles[kind])){
   assert(text(o[key]),id+"/"+key);
   page.push("## "+label,"",safe(o[key]),"")
  }
  assert(Array.isArray(o.zones)&&o.zones.length>0&&o.zones.length<=64,id+"/zones");
  const seen=new Set();
  for(const z of o.zones){
   assert(record(z)&&[z.part,z.detail,z.check].every(text)&&!seen.has(z.part.trim().toLowerCase()),id+"/zone");
   seen.add(z.part.trim().toLowerCase());
   page.push("### "+safe(z.part),"",safe(z.detail),"","- [ ] "+safe(z.check),"");
  }
  if(visual)assert(finite(o.box)&&o.box.length===4&&o.box.every(v=>v>=0&&v<=1)&&o.box[0]<o.box[2]&&o.box[1]<o.box[3],id+"/box");
  if(timed)assert(finite(o.time)&&o.time.length===2&&o.time[0]>=0&&o.time[0]<o.time[1],id+"/time");
  if(visual)page.push("## Расположение в кадре","", "Границы слева, сверху, справа и снизу — "+o.box.join(", ")+".","");
  if(timed)page.push((visual?"В кадре ":"Звучание ")+o.time.join("…")+" с. Конечная отметка исключена.","");
  for(const {a,b,reason} of joins)if(a===id||b===id)page.push("- Совмещение "+a+"/"+b+" — "+safe(reason));
  page.push("","[Проверить общую схему](layout.md)","")
  const axes=[];
  if(visual)axes.push([o.box[0],o.box[2]],[o.box[1],o.box[3]]);
  if(timed)axes.push(o.time);
  for(const [j,prev] of boxes.entries())if(axes.every(([l,r],k)=>l<prev[k][1]&&r>prev[k][0])){
   const pair=(j+1)+"/"+id;
   assert(links.has(pair),"overlap "+pair);
   layout.push("- Совмещение "+pair+" — "+links.get(pair));
   links.delete(pair)
  }
  boxes.push(axes);
  main.push("- ["+id+" · "+safe(o.name)+"]("+file+")");
  layout.push("- "+id+" · "+safe(o.name)+" — "+axes.map(x=>x.join("…")).join(" × "));
  docs[file]=page.join("\n")
 }
 assert(!links.size,"unused joins");
 if(kind==="photo"||kind==="mesh"){
  docs["layout.svg"]=projectionLayout(objects,joins,output);
  layout.splice(2,0,"![Схема кадра](layout.svg)","","Номера соответствуют карточкам. Оранжевым выделены согласованные пересечения прямоугольников.","")
 }
 if(timed)layout.push(...timeline(objects,joins));
 if(kind==="voice"&&record(input.job)&&Object.hasOwn(input.job,"text")){
  docs["speech.txt"]=spokenLine(input.job);
  main.push("","[Реплика без указаний диктору](speech.txt)","");
 }
 docs["layout.md"]=layout.join("\n")+"\n";
 docs["README.md"]=main.join("\n")+"\n\n[Расстановка и интервалы](layout.md)\n";
 return docs
}
function spokenLine(job){
 assert(text(job.text)&&job.text.match(/[\p{L}\p{N}]/gu)?.length>=4,"job.text");
 return job.text.trim();
}
export function mediaPayload(input){
 mediaBrief(input);
 const {job,kind}=input;
 assert(job&&text(job.topic)&&text(job.recipe),"job.topic/recipe");
 if(kind==="voice")spokenLine(job);
 return {topic:job.topic.trim(),recipe:job.recipe.trim(),enqueue:true,mode:"raw",count:1,mediaBrief:input};
}
export async function enqueueMedia(input,port,post=fetch){
 const payload=mediaPayload(input);
 assert(/^\d+$/.test(port)&&Number(port)>0&&Number(port)<=65535,"port");
 const origin="http://127.0.0.1:"+Number(port);
 const response=await post(origin+"/api/run",{
  method:"POST",headers:{Origin:origin,"Content-Type":"application/json"},
  body:JSON.stringify(payload),redirect:"error",signal:AbortSignal.timeout(15000)
 });
 const result=await response.json();
 assert(response.status===200&&!result.error&&typeof result.id==="string"&&result.id.trim(),
  "queue "+response.status+" "+(result.error??JSON.stringify(result)));
 return result.id;
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 const [, ,source,folder,flag,port,...rest]=process.argv;
 if(!source||!folder||rest.length||(flag!==undefined&&(flag!=="--enqueue"||!port)))throw Error("node media-brief.mjs input.json NEW_FOLDER [--enqueue PORT]");
 const input=JSON.parse(readFileSync(source,"utf8"));
 const docs=mediaBrief(input);
 if(flag)mediaPayload(input);
 mkdirSync(folder);
 for(const [file,body] of Object.entries(docs))writeFileSync(join(folder,file),body,{flag:"wx"});
 console.log("PLAN",Object.keys(docs).length);
 if(flag){
  writeFileSync(join(folder,"source.json"),JSON.stringify(input,null,2),{flag:"wx"});
  const id=await enqueueMedia(input,port);
  console.log("QUEUED",id);
  writeFileSync(join(folder,"queue.json"),JSON.stringify({id,source:"source.json"}),{flag:"wx"});
 }
}
