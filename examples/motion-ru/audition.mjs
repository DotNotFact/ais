// Local, read-only review of the actual job. Never signs a release.
import {readFileSync,readdirSync,writeFileSync,statSync,existsSync} from "node:fs";
import {join,resolve,basename,dirname} from "node:path";
import {createHash,randomInt} from "node:crypto";
import {parseArgs} from "node:util";
import {speechGuide} from "./audio-production/speech.mjs";
import {pairPage} from "./audio-production/pair.mjs";
const {values,positionals}=parseArgs({options:{compare:{type:"string"},stress:{type:"string"}},allowPositionals:true});
if(positionals.length!==1)throw Error("Укажите один каталог задания");
const dir=resolve(positionals[0]);
function timeline(folder){
const brief=join(folder,"brief");
const lines=new Map(),beats=[];
for(const file of readdirSync(brief).filter(f=>/^\d\d-[\w-]+\.json$/.test(f)).sort()){
 const page=JSON.parse(readFileSync(join(brief,file),"utf8"));
 for(const {kind,id,start,end,goal,contact} of page.items){
  if(kind==="action")beats.push([contact,id]);
  if(kind!=="speech")continue;
  const parsed=/^speech\.(\d+)\.(\d+)$/.exec(id);
  if(!parsed||+parsed[2]>2048||!Number.isInteger(start)||!Number.isInteger(end)||start<0||end<=start||typeof goal!=="string")
   throw Error("Invalid speech item");
  const [,row,n]=parsed;
  const line=lines.get(row)??{start,end,words:[]};
  if(line.words[n]!==undefined&&line.words[n]!==goal)throw Error("Speech changed across cut");
  line.words[n]=goal;line.start=Math.min(line.start,start);line.end=Math.max(line.end,end);
  lines.set(row,line);
 }
}
if(!lines.size||!beats.length)throw Error("Missing speech or actions");
const rows=[...lines.values()].map(l=>[l.words.join(" "),l.start,l.end]).sort((a,b)=>a[1]-b[1]);
if(rows.some(([text,start],i)=>!text.trim()||(i&&start<rows[i-1][2])))throw Error("Invalid speech timeline");
return {rows,beats};
}
const {rows,beats}=timeline(dir);
const guide=speechGuide(rows,values.stress?JSON.parse(readFileSync(values.stress,"utf8")):{});
if(values.compare!==undefined){
 const other=resolve(values.compare);
 if(dirname(other)!==dirname(dir)||!/^film-\d+$/.test(basename(other))||!/^film-\d+$/.test(basename(dir)))
  throw Error("Для сравнения выберите два соседних задания film- с номерами");
 if(JSON.stringify(timeline(other).rows)!==JSON.stringify(rows))throw Error("Текст или интервалы реплик различаются");
 const tracks=[dir,other].map(folder=>{
  const file=join(folder,"audio","voice.wav");
  const size=statSync(file).size;
  if(!size||size>64000000)throw Error("Проверьте размер voice.wav");
  const hash=createHash("sha256").update(readFileSync(file)).digest("hex");
  return {job:basename(folder),hash,src:"../"+basename(folder)+"/audio/voice.wav"};
 });
 if(tracks[0].hash===tracks[1].hash)throw Error("Дорожки диктора одинаковы");
 if(randomInt(2))tracks.reverse();
 writeFileSync(join(dir,"audition-pair.html"),pairPage(guide,tracks),{flag:"wx"});
}else{
for(const name of ["preview.mp4","audio/song.wav","audio/voice.wav"])
 if(!statSync(join(dir,name)).isFile())throw Error(name);
for(const [i,{reading,note}] of guide.entries())rows[i][0]=reading+(note?" · "+note:"");
const gaps=rows.flatMap(([,a],i)=>{
 const from=i?rows[i-1][2]:0;
 return a-from>=60?[[i?"Припев":"Запев",from,a]]:[]
});
rows.push(...gaps);rows.sort((a,b)=>a[1]-b[1]);
const rhythm=join(dir,"audio","rhythm.json");
const hits=existsSync(rhythm)?JSON.parse(readFileSync(rhythm,"utf8")).bass?.hitFrames:[];
if(hits?.length)for(const beat of beats){
 const t=beat[0];
 if(t<hits[0]||t>hits.at(-1))continue;
 const nearest=hits.reduce((a,b)=>Math.abs(a-t)<=Math.abs(b-t)?a:b);
 beat.push(t-nearest);
}
const data=JSON.stringify({rows,beats}).replaceAll("<","\\u003c");
writeFileSync(join(dir,"audition.html"),`<!doctype html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>AIS · Прослушивание</title>
<style>body{background:#12161d;color:#eef3fc;font:16px/1.45 system-ui;margin:3vw auto;padding:0 3vw;max-width:1180px}main{display:grid;grid-template-columns:1.55fr 1fr;gap:22px}video{width:100%;border-radius:12px;background:black}button{background:#252e3c;color:inherit;border:1px solid #465367;border-radius:8px;padding:10px;font:inherit;cursor:pointer;margin:3px}button:hover,button:focus-visible,button[aria-pressed=true]{background:#adead7;color:#091427}p,small{color:#bdcadd}section{display:flex;flex-wrap:wrap;align-items:center}article{position:sticky;top:15px;align-self:start}aside button{display:block;width:100%;text-align:left}h1{font-size:24px}@media(max-width:780px){main{display:block}article{background:#12161d;top:0;padding:5px 0}}</style>
<h1>AIS · Прослушивание по репликам</h1>
<main><article><video controls playsinline src="preview.mp4"></video>
<audio preload="metadata" src="audio/song.wav"></audio><audio preload="metadata" src="audio/voice.wav"></audio>
<section id="tracks"></section><p role="status"></p>
<small>Выберите фрагмент, затем сравните микс, песню и диктора. Знаки ударения подсказывают, как должна звучать реплика. Фактическое произношение проверьте на слух. Границы взяты из брифа для фразы целиком. Одобрение здесь не выставляется.</small></article>
<aside></aside></main><h2>Акценты движения</h2>
<p>Сдвиг в кадрах относительно ближайшего удара баса. Минус означает опережение, плюс — задержку. Между ударами возможна намеренная синкопа. Без уверенной серии ударов сдвиг не показан.</p><section id="hits"></section>
<script>
const {rows,beats}=${data};
const media=[...document.querySelectorAll("video,audio")],v=media[0],statusLine=document.querySelector("p");
let track=0,clip=["Весь ролик",0,968],timer,serial=0;
function add(where,label,fn){
 const b=document.createElement("button");b.textContent=label;b.onclick=fn;document.querySelector(where).append(b);return b
}
function stop(){serial++;cancelAnimationFrame(timer);media.forEach(m=>m.pause())}
function play(c){
 stop();clip=c;const token=serial;
 const [label,a,b]=c,start=Math.max(0,a/30-.14),end=b/30+.14;
 statusLine.textContent=label+" · "+a+"–"+b+" кадр";
 v.muted=track!==0;const m=media[track];v.currentTime=m.currentTime=start;
 const tick=()=>{if(token!==serial)return;if(v.currentTime>=end||v.ended){stop();return}
 if(m!==v&&Math.abs(m.currentTime-v.currentTime)>.08)m.currentTime=v.currentTime;
 timer=requestAnimationFrame(tick)};
 Promise.all([...new Set([v,m])].map(x=>x.play())).then(tick).catch(()=>{if(token===serial){stop();statusLine.textContent="Не удалось воспроизвести дорожку"}});
}
const buttons=["Микс","Песня","Диктор"].map((s,i)=>add("#tracks",s,()=>{track=i;buttons.forEach((b,j)=>b.setAttribute("aria-pressed",i===j));play(clip)}));
buttons[0].setAttribute("aria-pressed",true);add("#tracks","Стоп",stop);
v.onpause=()=>{if(v.paused)media.slice(1).forEach(m=>m.pause())};
for(const c of [["Весь ролик",0,968],...rows])add("aside",c[1]+" · "+c[0],()=>play(c));
for(const [f,id,d] of beats)add("#hits",f+" · "+id+(d==null?"":" ("+(d>0?"+":"")+d+")"),()=>play([id,Math.max(0,f-12),Math.min(968,f+12)]));
</script></html>`,{flag:"wx"});
}
