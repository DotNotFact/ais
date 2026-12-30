// Observable requirements travel with the brief. Source animation times are
// mapped to output frames here. Fixed UI cues already use the output clock.
export function requirements(scene,board,copy){
 const at=f=>board.outputFrame?.[f]??f;
 const labels=(start,end,words,goal)=>({kind:"labels",start,end,words,goal});
 switch(scene.id){
  case "network":return [labels(at(232),at(237),copy.labels,"Все шесть подписей видны вместе перед сборкой кольца.")];
  case "prompt":return [{kind:"turn",layer:"submit",start:scene.motion.submit.from,end:scene.motion.submit.to,
   turns:1,goal:"Стрелка делает один полный оборот без обратного хода. Перенос кнопки не считается поворотом."}];
  case "check":return board.repairLine?[
   labels(580,585,["ERROR","×",board.repairLine[0]],"Ошибка в строке и на месте куба."),
   {kind:"correction",start:585,end:613,goal:"Менять символы, сохранять крестик и ERROR до конца правки. Счётчик ещё не запущен."},
   labels(613,614,[board.repairLine[1],"✓","0%"],"Исправленная строка открывает сборку с нулевого процента."),
   {kind:"progress",start:613,end:637,goal:"Процент растёт без отката. Ошибка и крестик не возвращаются."}
  ]:[];
  case "tree":return [
   labels(at(744),at(746),copy.genealogy,"Все названия занимают свои позиции до роста ствола."),
   labels(at(797),at(817),copy.genealogy,"Все названия остаются вместе с готовой кроной во время покачивания.")
  ];
  default:return [];
 }
}

function visible(row){
 return (Array.isArray(row?.labels)?row.labels:[]).filter(l=>l?.alpha>=.5).map(l=>l.text);
}
export function failures(rows,page){
 const bad=[];
 for(const [index,rule] of (page.requirements??[]).entries()){
  const {start,end,kind}=rule;
  const reject=f=>bad.push(page.id+"/"+kind+"/"+index+"/"+f);
  if(!(Number.isInteger(start)&&Number.isInteger(end)&&page.start<=start&&start<end&&end<=page.end)){
   reject("interval");continue;
  }
  let last,angle=0,previous=-1,changed=false;
  for(let f=start;f<end;f++){
   const row=rows[f];
   if(kind==="turn"){
    const m=row?.motion?.[rule.layer]?.matrix;
    if(!Array.isArray(m)||!Number.isFinite(m[0])||!Number.isFinite(m[1])){reject(f);break}
    const current=Math.atan2(m[1],m[0]);
    if(last!==undefined){
     const step=Math.atan2(Math.sin(current-last),Math.cos(current-last));
     if(step<-.001){reject(f);break}
     angle+=step;
    }
    last=current;
    if(f===end-1&&Math.abs(angle-rule.turns*2*Math.PI)>.04)reject(f);
    continue;
   }
   const words=visible(row);
   if(kind==="labels"){
    // Keep multiplicity for repeated labels supplied by a short campaign.
    const missing=rule.words.some(word=>{
     const i=words.indexOf(word);
     if(i<0)return true;
     words.splice(i,1);return false;
    });
    if(missing){reject(f);break}
   }else if(kind==="correction"){
    if(!words.includes("ERROR")||!words.includes("×")||words.some(w=>/^\d+%$/.test(w))){reject(f);break}
    const glyph=words.find(w=>/^[\/#*$><]$/.test(w));
    if(glyph&&last&&last!==glyph)changed=true;
    last=glyph;
    if(f===end-1&&!changed)reject(f);
   }else if(kind==="progress"){
    const value=Number.parseInt(words.find(w=>/^\d+%$/.test(w)),10);
    if(words.includes("ERROR")||words.includes("×")||!Number.isFinite(value)||value<previous||
       value>100||(f===start&&value!==0)||(f===end-1&&value===0)){reject(f);break}
    previous=value;
   }else{reject("unknown");break}
  }
 }
 return bad;
}

// Keep one compact instruction per scene. A diagnostic may request another
// attempt but must never confer release approval or provide executable code.
export function repairTasks(plan,rows,comparisons=[]){
 const tasks=[];
 for(const [i,page] of plan.pages.entries()){
  const {id,start,end}=page;
  const errors=failures(rows,page);
  const m=Array.isArray(comparisons)?comparisons.find(s=>s?.id===id&&s.start===start&&s.end===end):null;
  const flagged=m&&(m.flags?.length||m.regressions?.length);
  if(!errors.length&&!flagged)continue;
  const [,kind,index,frame]=errors[0]?.split("/")??[];
  const spec=page.requirements?.[index];
  const span=m?.localRegression??m?.spans?.[0];
  const fits=Number.isInteger(span?.start)&&Number.isInteger(span?.end)&&
    start<=span.start&&span.start<span.end&&span.end<=end;
  const first=spec?spec.start:fits?span.start:start;
  const last=(spec?spec.end:fits?span.end:end)-1;
  const actions=page.items.filter(a=>a.kind==="action"&&a.start<=last&&a.end>first);
  const joins=[];
  if(i)joins.push([start-1,start]);
  if(i+1<plan.pages.length)joins.push([end-1,end]);
  tasks.push({scene:id,first,last,joins,goal:spec?.goal??page.intent,
   failedFrame:kind&&Number.isInteger(Number(frame))?Number(frame):null,
   actions:actions.map(a=>({id:a.id,contact:a.contact,beat:a.beat})),
   region:!spec&&fits&&Number.isInteger(span.row)&&Number.isInteger(span.column)&&
    span.row>=1&&span.row<=3&&span.column>=1&&span.column<=4?[span.row,span.column]:null,
   drift:!spec&&fits&&Number.isFinite(span.drift)?span.drift:null,
   review:"Перепроверьте указанный интервал и оба доступных стыка. Сохраните прочие сцены."});
 }
 return tasks;
}
