// Local blind listening. The assignment is stable for both listeners until reveal.
export function pairPage(guide,tracks){
 const data=JSON.stringify({guide,tracks}).replaceAll("<","\\u003c");
 return `<!doctype html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AIS · Сравнение дикторов</title>
<style>body{background:#12161d;color:#eef3fc;font:17px/1.5 system-ui;margin:4vh auto;padding:0 5vw;max-width:740px}
article{border-top:1px solid #465367;padding:18px 0}h1{font-size:26px}h2{font-size:20px;margin:0}
button,select{background:#253141;color:inherit;border:1px solid #536a84;padding:10px 16px;border-radius:8px;margin:6px 6px 6px 0;font:inherit;cursor:pointer}
button:hover,button:focus-visible,button[aria-pressed=true]{background:#adead7;color:#091427}
small,footer{color:#b4cbe0}button:disabled{opacity:.5;cursor:default}#bar{position:sticky;top:0;background:#12161d;padding:10px 0}</style>
<h1>Сравнение дикторов</h1>
<p>Прослушайте оба варианта каждой фразы при одинаковой громкости. Сравните ударения, паузы и естественность. Каждый слушатель заполняет свой экземпляр независимо.</p>
<div id="bar"><button id="stop">Стоп</button><span role="status"></span></div>
<main></main><footer>Ответы хранятся только в этой вкладке.</footer>
<button id="finish" disabled>Сохранить оценку и открыть варианты</button><pre></pre>
<script>
const {guide,tracks}=${data};
const audio=new Audio(),statusLine=document.querySelector('[role=status]'),finish=document.querySelector('#finish');
let active=null,end=0,token=0,timer;
function stop(){
 token++;cancelAnimationFrame(timer);audio.pause();
 if(active)active.setAttribute('aria-pressed','false');
 active=null;statusLine.textContent='';
}
document.querySelector('#stop').onclick=stop;
const votes=guide.map(({start,end:until,reading,note},i)=>{
 const box=document.createElement('article');document.querySelector('main').append(box);
 const add=(tag,text)=>{const el=document.createElement(tag);el.textContent=text;box.append(el);return el};
 add('h2',reading);add('small',note||'Сверьте дикцию и паузы.');add('br','');
 const heard=new Set();
 const pick=document.createElement('select');pick.disabled=true;pick.setAttribute('aria-label','Оценка фразы '+(i+1));
 for(const label of ['Выберите','A','B','Равны','Оба на доработку'])pick.add(new Option(label));
 tracks.forEach(({src},j)=>{
  const name=j?'B':'A',button=add('button','Слушать '+name);
  button.onclick=async()=>{
   stop();const current=token;active=button;button.setAttribute('aria-pressed','true');
   audio.src=src;audio.currentTime=start/30;end=until/30;
   statusLine.textContent='Фраза '+(i+1)+' · '+name;
   try{await audio.play()}catch{if(current===token){stop();statusLine.textContent='Не удалось открыть запись'}return}
   function tick(){
    if(current!==token)return;
    if(audio.currentTime>=end-0.001){stop();heard.add(j);pick.disabled=heard.size<2;return}
    if(audio.ended||audio.error){stop();statusLine.textContent='Запись короче фразы или повреждена';return}
    timer=requestAnimationFrame(tick);
   }
   tick();
  };
 });
 box.append(pick);
 pick.onchange=()=>{finish.disabled=votes.some(v=>!v.selectedIndex)};
 return pick;
});
finish.onclick=()=>{
 stop();
 const report={tracks:tracks.map(({job,hash},i)=>({variant:i?'B':'A',job,hash})),
  phrases:guide.map(({start,end,reading},i)=>({start,end,reading,vote:votes[i].value}))};
 const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([JSON.stringify(report,null,2)],{type:'application/json'}));
 a.download='ais-listening.json';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);
 document.querySelector('pre').textContent=report.tracks.map(t=>t.variant+' — '+t.job).join('\\n');
 votes.forEach(v=>v.disabled=true);finish.disabled=true;
 document.querySelectorAll('article button').forEach(b=>b.disabled=true);
};
</script></html>`;
}
