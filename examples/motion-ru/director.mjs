// Planning vocabulary restricted to operations available in the Canvas painter.
const vocabulary=[
 [/^tree-labels$/, "type","word stagger","Остановить орбиту. Раскрыть группы слов снизу вверх до роста ствола."],
 [/^cards$/, "trajectory","path animation","Развести входы и выходы карточек во времени. Сохранить зазор вокруг кнопки, после нажатия освободить центр для букв."],
 [/^focus$/, "interface","focus shift","Удержать панель целиком. Подсветить активную строку, дать время на чтение и дождаться исправления."],
 [/^(input|editor)$/, "interface","cursor typing","Раскрывать строку по символам, сохранить базовую линию."],
 [/^press$/, "interface","button press","Сжать кнопку под курсором и вернуть размер после контакта."],
 [/^hover$/, "interface","focus shift","Изменить контраст цели, удерживать подпись на месте."],
 [/^(trunk|branches|node-\d+)$/, "drawing","line animation","Вести конец линии от уже видимого родителя к узлу."],
 [/^(wave-left-to-right|wave-handoff|slide-right|ring-assembly|chevrons)$/, "trajectory","path animation","Вести опорную точку по траектории, сверить направление на выходе."],
 [/^(aperture|text-between-lines)$/, "reveal","mask reveal","Раскрывать маску от центра, проверить края на контакте."],
 [/^(word-group-(one|two|three|four)|typography|leaves-and-labels)$/, "type","word stagger","Разнести входы по времени, оставить последнюю строку для чтения."],
 [/^(signature|wordmark)$/, "type","opacity animation","Проявить надпись без сдвига, сохранить контраст до выхода."],
 [/^(star|vertical-pair|ripple|preview-object)$/, "shape","scale animation","Менять масштаб вокруг опоры, остановить движение до смены фокуса."]
];

function select({id,start,contact,end},primary){
 const match=vocabulary.find(([pattern])=>pattern.test(id));
 const [,family,technique,instruction]=match??[null,"manual","ease out",
  "Уточнить объект и допустимое движение. Предложить замедление к контакту."];
 return {id,start,contact,end,role:primary?"primary":"secondary",family,technique,instruction,review:!match};
}

function cut(page,next){
 const links=page.items.filter(x=>x.kind==="join");
 const link=links[0];
 if(!next&&links.length===0)return null;
 if(!next||links.length!==1||link.to!==next.id||page.end!==next.start||
    link.start!==page.end-1||link.end!==next.start+1||!link.goal)
  throw Error("Invalid join "+page.id);
 const shared=page.items.some(a=>a.id==="wave-left-to-right")&&next.items.some(a=>a.id==="wave-handoff");
 return {from:page.id,to:next.id,frames:[page.end-1,next.start],purpose:link.goal,
  outgoing:page.geometry.anchor,incoming:next.geometry.anchor,
  technique:shared?"cut on action":"match cut",
  check:shared?"Сверить положение гребня, фазу и скорость волны по обе стороны.":
   "Сопоставить опоры по форме или положению. Проверить направление взгляда и отсутствие скачка."};
}

export function directScenes(pages){
 if(!Array.isArray(pages)||!pages.length||new Set(pages.map(p=>p.id)).size!==pages.length)
  throw Error("Invalid pages");
 const styleDNA={
  composition:"Один центр внимания. Привязать движение к опоре сцены и сохранить поля вокруг текста.",
  typography:"Сохранять базовую линию и метрики Segoe UI. Проверять крайние размеры.",
  color:"Сохранить палитру исходной композиции. Акцентный цвет выделяет активную цель.",
  motion:"Сначала показать опору, затем действие и отклик. Проверить паузу после контакта.",
  sound:"Один главный акцент. Сверить с транзиентом и разборчивостью речи.",
  scope:"Одна сцена и соседние стыки. Не добавлять эффекты без проверки в Canvas."
 };
 const joins=[];
 const scenes=pages.map((page,i)=>{
  const {id,start,end,intent,focus,geometry,cue,items}=page;
  if(!id||![start,end,cue?.frame].every(Number.isSafeInteger)||start<0||
     !(start<=cue.frame&&cue.frame<end)||!geometry?.anchor||!Array.isArray(items))
   throw Error("Invalid scene "+id);
  const events=items.filter(a=>a.kind==="action");
  if(!events.length||new Set(events.map(a=>a.id)).size!==events.length||
     events.some(a=>!a.id||![a.start,a.contact,a.end].every(Number.isSafeInteger)||
       !(start<=a.start&&a.start<a.contact&&a.contact<a.end&&a.end<=end)))
   throw Error("Invalid actions "+id);
  const distance=a=>Math.abs(a.contact-cue.frame);
  const lead=events.reduce((a,b)=>distance(b)<distance(a)?b:a);
  const speechAtContact=items.some(a=>a.kind==="speech"&&a.start<=lead.contact&&lead.contact<a.end);
  const rhythm={cue,measured:false,primary:lead.id,offsetFrames:lead.contact-cue.frame,
   beforeContact:lead.contact-start,afterContact:end-lead.contact-1,
   speechAtContact,audio:speechAtContact?"Сохранить слог открытым, убрать конкурирующий удар.":
    "Сопоставить контакт с атакой звука. Проверить смещение на записи."};
  const entry=joins.at(-1)??null;
  const exit=cut(page,pages[i+1]);
  if(exit)joins.push(exit);
  return {id,start,end,intent,focus,geometry,rhythm,actions:events.map(a=>select(a,a===lead)),entry,exit};
 });
 return {status:"UNREVIEWED",styleDNA,scenes,joins};
}
