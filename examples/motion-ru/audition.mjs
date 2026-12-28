// Local, read-only review of the actual job. Never signs a release.
import {readFileSync,readdirSync,writeFileSync,statSync,existsSync} from "node:fs";
import {join,resolve} from "node:path";
const dir=resolve(process.argv[2]||"");
const brief=join(dir,"brief");
for(const name of ["preview.mp4","audio/song.wav","audio/voice.wav"])
 if(!statSync(join(dir,name)).isFile())throw Error(name);
const lines=new Map(),beats=[];
for(const file of readdirSync(brief).filter(f=>/^\d\d-[\w-]+\.json$/.test(f)).sort()){
 const page=JSON.parse(readFileSync(join(brief,file),"utf8"));
 for(const {kind,id,start,end,goal,contact} of page.items){
  if(kind==="action")beats.push([contact,id]);
  if(kind!=="speech")continue;
  const [_,row,n]=id.split(".");
  const line=lines.get(row)??{start,end,words:[]};
  line.words[n]=goal;line.end=Math.max(line.end,end);
  lines.set(row,line);
 }
}
if(!lines.size||!beats.length)throw Error("Missing speech or actions");
const rows=[...lines.values()].map(l=>[l.words.join(" "),l.start,l.end]).sort((a,b)=>a[1]-b[1]);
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
<small>Выберите фрагмент, затем сравните микс, песню и диктора. Слушайте переходы между голосами, окончания слов и ударения. Названия фрагментов взяты из брифа. Одобрение здесь не выставляется.</small></article>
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
