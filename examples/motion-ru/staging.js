// Seekable functions of the output frame. No state, model calls or wall clock.
globalThis.AISStage=(()=>{
 const ramps=Object.freeze({
  smooth:t=>t*t*(3-2*t),
  settle:t=>1-(1-t)**3,
  spring:t=>1+(t-1)**2*(2.5*t-1)
 });
 const presets=Object.freeze({
  story:{layout:"orbit",entry:"settle",angle:1,zoom:1,delay:.55},
  craft:{layout:"cascade",entry:"spring",angle:.036,zoom:.78,delay:.74},
  interface:{layout:"tiles",entry:"smooth",angle:0,zoom:.92,delay:.8}
 });
 function ramp(t,start,end,key="smooth"){
  if(!(end>start)||!Number.isFinite(t)||!Object.hasOwn(ramps,key))throw Error("Invalid motion ramp");
  return ramps[key](Math.max(0,Math.min(1,(t-start)/(end-start))))
 }
 function resolve(id="story"){
  if(!Object.hasOwn(presets,id))throw Error("Unknown staging");
  return presets[id]
 }
 const examples={
  story:{name:"Орбита",phrase:"Разверни карточки веером вокруг кнопки и разведи их от центра.",tags:["веер","вращение","звезда"]},
  craft:{name:"Каскад",phrase:"Собери карточки по очереди сверху вниз с мягкой пружиной.",tags:["лесенка","поочерёдно","пружина"]},
  interface:{name:"Сетка",phrase:"Открой плитки маской в две стороны от центральной кнопки.",tags:["шторка","плитки","маска"]}
 };
 function describe(id){
  resolve(id);
  const info=examples[id];
  return {id,name:info.name,phrase:info.phrase,tags:[...info.tags]}
 }
 function cardWindow(id,i){
  if(!Number.isInteger(i)||i<0||i>=12)throw Error("Invalid card");
  const at=436+i*resolve(id).delay;
  return {at,settled:at+7,leave:470+i*.38,finish:491+i*.38}
 }
 function cardBounds(){
  return [Math.floor(cardWindow("story",0).at),Math.floor(cardWindow("story",11).finish)+1]
 }
 function card(id,t,i,contact=467){
  const punch=1+.035*ramp(t,contact-3,contact)*(1-ramp(t,contact,contact+5));
  const {at,settled,leave,finish}=cardWindow(id,i);
  const p=resolve(id),enter=ramp(t,at,settled,p.entry);
  const exit=ramp(t,leave,finish);
  const alpha=ramp(t,at,at+(p.layout==="orbit"?4:6))*(1-ramp(t,finish-10,finish));
  const j=i%4,k=Math.floor(i/4);
  if(p.layout==="orbit"){
   // Rotate about the inner edge. The fan and the individual twist reverse together.
   const a=Math.PI-i*Math.PI/6,d=274-65*enter+435*exit;
   const twist=-.34*(1-enter)+.43*ramp(t,443,468)-.44*exit;
   return {x:-d*Math.sin(a),y:d*Math.cos(a),angle:a+twist,scale:(.76+.64*enter)*punch,alpha}
  }
  const side=j<2?-1:1,craft=p.layout==="cascade";
  const scale=punch*(craft?.89:.73)*(.72+.28*enter);
  const reveal=craft?1:ramp(t,at,settled);
  return {mask:reveal<1?{x:side<0?144-288*reveal:-144,width:288*reveal}:null,
   x:(j-1.5)*(craft?346:326)+side*(129+360*exit)+(craft?88*(k-1):-side*70*(1-enter)),
   y:(k-1)*(craft?355:347)-222*scale+(craft?-710*(1-enter)+36*Math.sin(i*2):0),
   angle:craft?-.18+.32*Math.sin(i*2)-.35*(1-enter):0,scale,alpha}
 }
 function pairFocus(t,i){
  const pair=Math.floor(i/2);
  const [a,b,c,d]=[[162,172,184,191],[184,191,203,211],[203,211,225,237]][pair];
  return ramp(t,a,b)*(1-ramp(t,c,d))
 }
 // Same six heads on either side of the network / lens cut.
 function ring(t,i,turn=0){
  const order=[0,1,5,4,2,3];
  if(!Number.isFinite(t)||!Number.isInteger(i)||i<0||i>=order.length)throw Error("Invalid ring head");
  const elapsed=t-256;
  const phase=-2.41+order[i]*Math.PI/3+.048*elapsed+.0016*elapsed*elapsed+turn*ramp(t,270,279);
  const radius=382+29*ramp(t,257,270);
  return {x:960+radius*Math.cos(phase),y:540+radius*Math.sin(phase),phase,radius,
   length:.035+.34*ramp(t,258,270)+.68*ramp(t,270,278),
   width:5+33*ramp(t,263,275),opacity:1-ramp(t,275,281)}
 }
 const segmenter=new Intl.Segmenter("ru",{granularity:"grapheme"});
 const letters=text=>Array.from(segmenter.segment(text),s=>s.segment);
 function fragments(title){
  const words=title.trim().split(/\s+/u);
  if(words.length>1){
   if(words.length<=3)return words;
   const n=Math.ceil(words.length/3);
   return [words.slice(0,n),words.slice(n,2*n),words.slice(2*n)].filter(a=>a.length).map(a=>a.join(" "))
  }
  const glyphs=letters(title);
  const mid=Math.ceil(glyphs.length/2);
  return glyphs.length<=3?[title]:[glyphs.slice(0,mid).join(""),glyphs.slice(mid).join("")]
 }
 function transfer(t,i){
  const split=ramp(t,489,498),move=ramp(t,498+i*2,514+i*2);
  return {split,move,scale:1+.16*split-.99*move,fade:1-ramp(move,.82,1),
   fill:ramp(t,485+i,493+i),lift:Math.sin(Math.PI*move)}
 }
 function camera(id,t,spread,spin){
  const p=resolve(id);
  return {angle:p.angle*spin,scale:1+(spread-1)*p.zoom,
   turn:p.layout==="orbit" ? .68*ramp(t,433,447)+.32*ramp(t,440,467) : ramp(t,430,469),
   lift:p.layout==="orbit" ? .8*ramp(t,474,483)+.2*ramp(t,481,491) : ramp(t,473,481),
   submitAlpha:p.layout==="orbit"?1-ramp(t,485,490):1-ramp(t,476,483),
   shutter:p.layout==="orbit"
    ?9*(1-ramp(t,441,451))+7*(1-ramp(t,465,470))+13*ramp(t,472,480)
    :12*(1-ramp(t,441,451))+3*(1-ramp(t,465,470))+8*ramp(t,472,480)}
 }
 const scenes=Object.freeze(["idea","question","network","iris","prompt","build","check","tree","final"]);
 function score(defaultId="story",selection){
  resolve(defaultId);
  if(selection!==undefined&&(!selection||typeof selection!=="object"||Array.isArray(selection)||
     Object.keys(selection).length!==scenes.length||!scenes.every(id=>Object.hasOwn(selection,id)&&typeof selection[id]==="string")))
    throw Error("Incomplete staging score");
  return Object.freeze(Object.fromEntries(scenes.map(id=>{
   const style=selection===undefined?defaultId:selection[id];
   resolve(style);
   return [id,style]
  })))
 }
 // Magnitudes vary independently of the beat clock. No spring shifts a contact.
 const cues={
  idea:{rail:36,overshoot:.15},question:{turn:.07,throw:28},
  network:{push:.084,amplitude:66},iris:{turn:.26,star:.15},
  prompt:{},build:{rack:.27,rows:17},check:{pan:118,push:.5},
  tree:{wind:24,arc:143},final:{tilt:-.8,travel:42}
 };
 function direct(styles){
  const values={};
  for(const id of scenes){
   const style=styles[id],strength={story:1,craft:1.24,interface:.48}[style];
   const params=Object.fromEntries(Object.entries(cues[id]).map(([k,v])=>[k,v*strength]));
   // A reduced camera move must not mute the wave itself.
   if(id==="network"){
    params.amplitude={story:66,craft:78,interface:60}[style];
    params.push={story:.084,craft:.092,interface:.077}[style]
   }
   if(id==="build")params.rows={story:17,craft:21,interface:12}[style];
   values[id]=Object.freeze({style,...params});
  }
  return Object.freeze(values)
 }
 // A pure function of output time. A seek never inherits a partially fixed line.
 function repair(t,[before,after]){
  if(!Number.isFinite(t)||typeof before!=="string"||typeof after!=="string"||before===after)
   throw Error("Invalid repair");
  let first=0;
  while(before[first]===after[first])first++;
  const state=t<568?"idle":t<585?"error":t<613?"editing":t<650?"building":"ready";
  const progress=ramp(t,613,650);
  const cursor=first+Math.floor((after.length-first)*ramp(t,585,613,"smooth"));
  const glyph="/#*$><"[Math.floor(t)%6];
  const text=state==="editing"?after.slice(0,cursor)+glyph+before.slice(cursor+1):
   state==="idle"||state==="error"?before:after;
  return {state,progress,text,cursor,first,failed:state==="error"||state==="editing",
   fill:ramp(t,613,625)*(1-ramp(t,630,642))};
 }
 // Output-frame cues survive a remapped source clock.
 function typed(entry,t){
  const chars=letters(entry);
  return chars.slice(0,Math.ceil(Math.max(0,Math.min(1,(t-375)/10))*chars.length)).join("")
 }
 function keyboard(board,editor=true){
  const events=[];
  const entry=board.shots[5].caption;
  for(let f=376;f<=385;f++)if(typed(entry,f)!==typed(entry,f-1))events.push({frame:f,kind:"type"});
  events.push({frame:board.clock.press.contact,kind:"press"});
  if(editor){
   // A mechanical click marks a newly accepted glyph, not the cycling noise glyph.
   if(board.repairLine){
    let cursor=repair(585,board.repairLine).cursor;
    for(let frame=586;frame<613;frame++){
     const next=repair(frame,board.repairLine).cursor;
     if(next>cursor)events.push({frame,kind:"repair"});
     cursor=next;
    }
   }
   events.push({frame:613,kind:"accept"});
  }
  return events;
 }
 // Keep the peak on the requested frame. Spread exposure across adjacent frames.
 function lightEnvelope(elapsed){
  return [.22,.44,.68,.55,.245,.04][elapsed+2]??0
 }
 return Object.freeze({describe,letters,fragments,transfer,pairFocus,ring,keyboard,typed,repair,lightEnvelope,cardBounds,cardWindow,card,camera,resolve,ramp,score,direct,scenes,ids:Object.freeze(Object.keys(presets))})
})();
