// Text sources shared with the offline director. No canvas required.
globalThis.filmCopy=function(client){
 const studio=client?.studio,campaign=client&&!client.reference;
 const vocabulary=campaign?client.nodes:["brand.svg","voice.wav","сценарий","слои","титры","фокус","музыка","камера","ритм","эскиз","правки","свет","детали","монтаж","графика","движение"];
 const lead=campaign?client.brand:studio?"Столько":"Много",terms=campaign?[client.nodes[0],client.nodes[1],client.nodes[2]]:studio?["идей","эскизов","дублей"]:["сигналов","вкладок","мыслей"];
 const labels=campaign?client.nodes:studio?["Бриф","Сайт","Эскиз","Сценарий","Таймлайн","Рендер"]:["12 сообщений","Ссылки","Эскиз","Сценарий","Встреча в пять","Срок сдачи"];
const genealogy=studio?["Бриф","Сайт","Идея","Формат","Тон","Слоган","Эскизы","Сцены","Камера","Маски","Кривые","Свет","Музыка","Бас","Пульс","Удары","Тема","Микс","Голос","Текст","Дубли","Паузы","Акцент","Тембр","Сборка","Слои","Стыки","Цвет","Титры","Экспорт"]:campaign?Array.from({length:30},(_,i)=>client.nodes[i%6].slice(0,9)):["Почта","Шаблоны","Кадры","Встречи","Отзывы","Отчёты","Эскизы","Файлы","Клиенты","Задачи","Ссылки","Архив","Идеи","Сцены","Люди","Данные","Титры","Образы","Заметки","Текст","Ритм","Звук","Обложка","Движение","Свет","Контраст","Линии","Фокус","Цвет","Тени"];
  const stages=campaign?[client.product,client.cta,client.brand]:studio?["эскиза","кадра","премьеры"]:["идей","работы","открытий"];
 function editorLines(failed){
  const lines=["using System.Threading;","using System.Threading.Tasks;","","static class Renderer","{","  public static async Task Run(","    Frame frame, CancellationToken ct)","  {","    ct.ThrowIfCancellationRequested();",failed>.5?"    await EncodeAsync(frame, ct);":"    await frame.EncodeAsync(ct);","  }","}"];
  if(studio){
   lines.splice(0,lines.length,
    'import {renderMedia} from',
    '  "@remotion/renderer";',"",
    'await renderMedia({',
    '  composition,','  serveUrl,','  inputProps,',
    '  codec: "h264",','  pixelFormat: "yuv420p",',
    failed>.5?'  outputLocation: null,':'  outputLocation: "ais.mp4",',
    '  onProgress,','});');
  }
  if(campaign){
   lines.splice(0,lines.length,client.brand,"",...client.nodes.slice(0,5).flatMap(x=>[x,""]),client.cta);
  }
  return lines;
 }
 const particle=i=>i%6===5?["/","‹","›","*"][Math.floor(i/6)%4]:vocabulary[i%vocabulary.length];
 return {vocabulary,particle,lead,terms,labels,genealogy,stages,editorLines};
};
// Composition space in 1920 x 1080 units. Every frame is seekable.
globalThis.createFilmPainter=function(el,board,direction,width,audit=false,client=null){
if(client?.reference)client={...client,brand:"AIS"};
const reference=client?.reference,studio=client?.studio;
const cue=AISStage.direct(AISStage.score(client?.stage,client?.staging));
const pop=(f,at,amount=.15)=>out(f,at,at+7)+amount*E(f,at+2,at+5)*(1-E(f,at+5,at+11));
const campaign=client&&!reference;
const copy=globalThis.filmCopy(client);
const clock=board.sourceClock??board.clock;
const groupNames=['one','two','three','four'];
// Editorial keys use output frames. Monotone cubic tangents avoid overshooting
// a pose or introducing a stop at every intermediate key.
function track(id,name,t=displayFrame){
 const k=direction.scenes.find(s=>s.id===id).tracks[name];
 if(t<=k[0][0])return k[0][1];
 const i=k.findIndex(p=>p[0]>=t);
 if(i<0)return k.at(-1)[1];
 const slope=j=>(k[j+1][1]-k[j][1])/(k[j+1][0]-k[j][0]);
 const tangent=j=>{
  if(j===0||j===k.length-1)return 0;
  const a=slope(j-1),b=slope(j);
  return a*b>0?2*a*b/(a+b):0
 };
 const [x,a]=k[i-1],[y,b]=k[i],u=(t-x)/(y-x);
 return a+(b-a)*ease(u)+(y-x)*u*(1-u)*((1-u)*tangent(i-1)-u*tangent(i))
}
function fitted(str,x,y,max,size,color,weight=600,align="center"){
 c.font=weight+" "+size+"px 'Segoe UI', Arial";
 const scale=Math.min(1,max/Math.max(1,c.measureText(str).width));
 if(size*scale<19){
  if(!inspection)throw Error("Text too wide at frame "+frame);
  inspection.result.issues.push({kind:"fit",text:str,size:size*scale});
 }
 label(str,x,y,size*scale,color,weight,align)
}
el.width=width; el.height=width*9/16;
let c=el.getContext("2d",{alpha:false,willReadFrequently:true});
const TAU=Math.PI*2, sin=Math.sin, cos=Math.cos, ink="#070c21", paper="#fff8eb", blue="#103dff";
const clamp=x=>Math.max(0,Math.min(1,x)), seq=(x,a,b)=>clamp((x-a)/(b-a));
const ease=t=>t*t*(3-2*t), E=(x,a,b)=>ease(seq(x,a,b)), out=(x,a,b)=>1-(1-seq(x,a,b))**4;
function random(seed){return ()=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296)}
function block(x,y,w,h,color,r=0){c.fillStyle=color;if(r){c.beginPath();c.roundRect(x,y,w,h,r);c.fill()}else c.fillRect(x,y,w,h)}
function dot(x,y,r,color){if(r>0){c.beginPath();c.arc(x,y,r,0,TAU);c.fillStyle=color;c.fill()}}
function text(str,x,y,size,color,weight=500,align="center",face="Segoe UI",primary=false){
 c.fillStyle=color;c.font=weight+" "+size+"px '"+face+"', Arial";c.textAlign=align;c.textBaseline="middle";inspection?.text(c,str,x,y,primary);c.fillText(str,x,y);
}
function stroke(path,color,w=2){c.strokeStyle=color;c.lineWidth=w;c.stroke(new Path2D(path))}
function place(x,y,z,theta,fn,a=1){
 c.save(); c.globalAlpha*=clamp(a); c.translate(x,y); c.scale(z,z);c.rotate(theta);fn();c.restore()
}
function stops(g,colors){colors.forEach((v,i)=>g.addColorStop(i/(colors.length-1),v));return g}
function sky(...colors){return stops(c.createLinearGradient(0,0,0,1080),colors)}
function glow(x,y,r,rgb,a=1){dot(x,y,r,stops(c.createRadialGradient(x,y,0,x,y,r),["rgba("+rgb+","+a+")","rgba("+rgb+",0)"]))}
const cache=new Map();
// Composite moving artwork once so type, fills and masks share the same blur.
// Never sample previous frames: rendering must remain seekable in the queue.
let surface;
function movingLayer(px,drawLayer){
 if(px<.25)return drawLayer();
 const target=c;
 if(!surface){
  surface=document.createElement("canvas");
  surface.width=el.width;surface.height=el.height;
 }
 c=surface.getContext("2d",{willReadFrequently:true});
 c.save();
 try{
  c.resetTransform();c.clearRect(0,0,surface.width,surface.height);
  c.setTransform(target.getTransform());c.globalAlpha=target.globalAlpha;
  drawLayer()
 }finally{c.restore();c=target}
 c.save();c.resetTransform();c.globalAlpha=1;
 c.filter="blur("+(px*width/1920)+"px)";c.drawImage(surface,0,0);c.restore()
}
function plate(id,fn){
 if(!cache.has(id)){
  const src=document.createElement("canvas");src.width=1920;src.height=1080;
  let old=c;c=src.getContext("2d",{willReadFrequently:true});fn();c=old;cache.set(id,src)
 }
 return cache.get(id)
}
function haze(seed,n){
 const rand=random(seed);
 for(let i=0;i<n;i++){
 let x=rand()*2020-50,y=rand()*810;
 place(x,y,1,0,()=>{c.scale(1,.14+rand()*.16);glow(0,0,70+rand()*380,"255,255,255",rand()*.36)})}
}
function noise(){
 let rand=random(959);
 const im=c.createImageData(1920,1080);
 for(let i=0;i<im.data.length;i+=4){let v=rand()<.5?255:0;im.data[i]=im.data[i+1]=im.data[i+2]=v;im.data[i+3]=rand()*255*direction.tokens.grain}
 c.putImageData(im,0,0)
}
// All motion is seekable. Frame numbers are absolute, the shot clock follows the score.
const beat=board.fps*60/direction.audio.bpm;
let frame=0,displayFrame=0,scene,protectedText=[],seen=new Set();
function bez(x,[a,b,d,e]){
 let l=0,h=1;
 const calc=(u,v,t)=>3*t*(1-t)*((1-t)*u+t*v)+t**3;
 for(let j=0;j<14;j++){let t=(l+h)/2;if(calc(a,d,t)<x)l=t;else h=t}
 return x<=0?0:x>=1?1:calc(b,e,(l+h)/2)
}
function life(index){
 const {enter,hold,exit}=scene.layers[index],age=frame-scene.start-enter.offset;
 const len=ms=>Math.round(ms*board.fps/1000);
 const arrive=bez(seq(age,0,len(enter.ms)),direction.tokens.easing[enter.curve]);
 const leave=scene.transition.kind==="hold"?0:bez(seq(frame,scene.end-len(exit.ms),scene.end),direction.tokens.easing[exit.curve]);
 return {arrive,leave,drift:sin(age*.066)*hold.px}
}
function checkLabel(str,x,y,size,weight,align="left",face="Segoe UI"){
 if(c.globalAlpha<.7)return;
 c.font=weight+" "+size+"px '"+face+"', Arial";c.textAlign=align;c.textBaseline="middle";
 const m=c.measureText(str),t=c.getTransform(),k=1920/width;
 // Transform all four glyph bounds, including rotation and skew.
 const points=[x-m.actualBoundingBoxLeft,x+m.actualBoundingBoxRight].flatMap(X=>
   [y-m.actualBoundingBoxAscent,y+m.actualBoundingBoxDescent].map(Y=>t.transformPoint({x:X,y:Y})));
 const xs=points.map(p=>p.x*k),ys=points.map(p=>p.y*k);
 const box=[Math.min(...xs),Math.min(...ys),Math.max(...xs),Math.max(...ys)];
 const [a,b,u,v]=box,gap=scene.geometry.clearance;
 if(a<direction.project.safe||b<direction.project.safe||u>1920-direction.project.safe||v>1080-direction.project.safe)
 throw Error("safe area "+frame+" "+str);
 for(const [x0,y0,x1,y1,label] of protectedText)if(a<x1+gap&&b<y1+gap&&u>x0-gap&&v>y0-gap)
 throw Error("overlap "+frame+" "+str+" / "+label);
 protectedText.push([...box,str]);seen.add(scene.id)
}
function label(str,x,y,size,color,weight=600,align="left",face="Segoe UI"){
 if(!inspection)checkLabel(str,x,y,size,weight,align,face);
 text(str,x,y,size,color,weight,align,face,true)
}
function clipRect(name,x,y,w,h,revealing=false){
 c.beginPath();c.rect(x,y,w,h);c.clip();
 inspection?.push(c,name,[x,y,w,h],revealing)
}
function restoreMask(){
 inspection?.pop();c.restore()
}
function title(f){
 block(0,0,1920,1080,ink);
 const x=960,y=540,expand=1,vanish=1-E(f,72,81),spread=out(f,57,98);
 const onset=clock["text-between-lines"].contact;
 const impact=E(f,32,onset)*(1-E(f,onset,onset+8));
 const accent=E(f,47,52)*(1-E(f,52,59));
 const {particle}=copy;
 const flare=(at,w)=>Math.exp(-(((f-at)/w)**2));
 const [intro,group]=direction.scenes[0].lightHits;
 const [cutA,cutB]=direction.scenes[1].lightHits;
 // The lighting edit belongs to the master, not the retimed object clock.
 const hit=displayFrame-intro;
 if(hit<26){
  const u=E(hit,-2,25),strength=(1-E(hit,12,26))*(.09+.13*flareLight(hit));
  const veil=c.createLinearGradient(0,0,1920,1080);
  const axis=.14+.72*u;
  for(const [k,v] of [[0,"#111f50"],[axis-.12,"#182e72"],[axis,"#3865ff"],[axis+.12,"#182e72"],[1,"#111f50"]])veil.addColorStop(k,v);
  place(0,0,1,0,()=>block(0,0,1920,1080,veil),strength)
 }
 function flareLight(t){return Math.exp(-((t/2.5)**2))}
 glow(x,y,740,"38,89,255",.25*flareLight(displayFrame-group));
 const elapsed=displayFrame-(displayFrame<cutB-2?cutA:cutB);
 const exposure=.08*AISStage.lightEnvelope(elapsed);
 if(exposure){
  const veil=elapsed<=0?c.createRadialGradient(640,350,0,640,350,1250):c.createLinearGradient(0,0,265,1050);
  const tones=elapsed<=0?["#fff5f1","#e9d3d5","#a494a9"]:["#070919","#96837e","#fff7dc"];
  place(0,0,1,0,()=>block(0,0,1920,1080,elapsed<0?"#cac9d8":stops(veil,tones)),exposure);
  if(elapsed===0||elapsed===1){
   const edge=displayFrame<cutB?104:62;
   const shade=c.createLinearGradient(0,edge-55,0,edge);
   block(0,0,1920,edge,stops(shade,["#070919","#07091900"]))
  }
 }
 if(displayFrame===cutB+2||displayFrame===cutB+3)
  glow(1040,540,545,"255,212,190",displayFrame===cutB+2?.49:.18);
 if(displayFrame>=cutB+4&&displayFrame<=cutB+15)
  glow(1000,540,555,"235,46,99",.8*flare(cutB+10,1.25));
 glow(x,y,540,"32,45,165",.04+.04*expand);
 // The recording starts on a computer desktop. Recreate just the slit in the composition.
 place(x,y,1,0,()=>{
  const gap=31+4*impact,wide=campaign?272:204;
  for(const sign of [-1,1]){
   const reach=200+1100*out(f,0,9);
   block(-reach,sign*gap,2*reach,2+impact,"#485678");
   const tip=wide+800*E(f,0,12);
   block(sign*tip-55,sign*gap,110,3,"#b6d6ff");
   const v=E(f,onset,onset+6);
   const sep=E(f,32,onset);
   const slit=sign*(4+16*E(f,18,30)+(wide-20)*sep);
   place(slit,0,1,.43,()=>block(-3,-23,6,46,"#edf1ff"),1-E(f,44,50));
   const rail=sign<0?-wide:-wide+123+92*E(f,46,51)+(2*wide-215)*E(f,51,57);
   for(const d of [-1,1]){
    block(rail,d>0?gap:-gap-700*v,2.4,700*v,"#7281b0");
   }
   const jump=pop(f,clock.chevrons.begin);
   const distance=sign*(wide+66+95*(1-jump));
   place(distance,-1,jump,-.04,()=>{
    c.lineWidth=3.8;c.strokeStyle="#f1f3ff";c.beginPath();
    c.moveTo(-sign*12,-12);c.lineTo(1,0);c.lineTo(-sign*12,12);c.stroke()
   },E(f,clock.chevrons.begin,clock.chevrons.contact-1));
  }
 },vanish);
 const rand=random(31);
 for(let i=0;i<36;i++){
  const angle=i*2.39996,depth=rand(),distance=(255+depth*415)*(1+spread*.39+.86*E(f,86,120));
  const spin=angle+.13*spread+.15*E(f,76,94);
  const ax=x+distance*cos(spin),ay=y+distance*.59*sin(spin);
  const glyph=f<76?["/","<",">","*","/"][i%5]:particle(i);
  const at=clock['word-group-'+groupNames[i%4]].begin,hit=pop(f,at);
  const size=f<76?45+depth*18:24+depth*14,zoom=(.8+depth*.45)*hit;
  c.font="500 "+size+"px Consolas, Arial";
  const extent=c.measureText(glyph).width*zoom/2+32;
  const edge=E(Math.min(ax-extent,1920-ax-extent,ay-54,1026-ay),0,58);
  const clear=E(Math.max(Math.abs(ax-x)-extent-270,Math.abs(ay-y)-95),0,46);
  const a=E(f,at,at+3)*(1-E(f,98+depth*7,105+depth*6))*(1-.82*E(f,73,76)*(1-E(f,76,79)));
  if(a*edge*clear===0)continue;
  place(ax+cue.question.throw*cos(angle)*(hit-1),ay+cue.question.throw*sin(angle)*(hit-1),zoom,.18*(1-hit),()=>{
   c.shadowBlur=18*(1-depth)+22*(1-E(f,at,at+6));c.shadowColor="#93acff";
   if(i%7===0&&f>=76)dot(0,0,5+depth*7,i%2?"#5fc9ff":"white");
   else text(glyph,0,0,size,"#c6cfed",500,"center","Consolas")
  },a*edge*clear*(.46+depth*.54))
 }
 const cross=(at,d)=>E(f,at,at+d);
 const huge=cross(93,7);
 const move=seq(f,clock['slide-right'].begin,124);
 glow(960,y,218,"49,89,255",.55*accent);
 const scale=1+.045*accent+.26*cross(59,38)+.58*huge;
 const {lead,terms}=copy;
 const word=terms[f<76?0:f<96?1:2];
 const box=campaign?480:378;
 const alpha=1-E(f,122,125);
 const shift=move*1234;
 place(x-shift,y,scale,0,()=>{
  c.save();
  clipRect("title",-box*.5,-78,box,156);
  const wipe=E(f,98,103)-E(f,105,110);
  c.save();c.transform(1,0,-.28,1,0,0);
  block(-box*.5+14+box*E(f,105,110),-37,(box-28)*wipe,74,"#ff164f");
  c.restore();
  const parts=studio?["Так","много",word]:[lead,word];
  const sizes=parts.map((w,i)=>i===parts.length-1?45+6*huge:39);
  const widths=parts.map((w,i)=>{c.font="600 "+sizes[i]+"px 'Segoe UI', Arial";return c.measureText(w).width});
  const total=widths.reduce((a,b)=>a+b)+12*(parts.length-1);
  const ratio=Math.min(1,(box-46)/total);
  let cursor=-total/2;
  for(const [i,w] of parts.entries()){
   const last=i===parts.length-1;
   const at=last?(f>=96?96:f>=76?76:clock['vertical-pair'].contact):onset+i*5;
   const enter=out(f,at,at+5),flash=flare(at+2,2);
   if(enter>0&&alpha>0)place((cursor+widths[i]/2)*ratio,12*(1-enter),ratio,0,()=>{
    const blur=34*flash+18*flare(104,2);
    glow(0,0,widths[i]*.95,last?"109,191,255":"52,88,255",.56*flash);
    if(blur>.1){c.shadowBlur=blur;c.shadowColor=last?"#fff1c8":"#5a89ff"}
    const color=wipe>.96?"#3d1022":last||f>=105||flash>.74?"white":"#507aff";
    if(shift>520)text(w,0,0,sizes[i],color,600);
    else fitted(w,0,0,widths[i]+1,sizes[i],color,600)
   },enter);
   cursor+=widths[i]+12
  }
  restoreMask();
 },alpha);
 glow(x+126,y,246,"255,207,167",.46*flare(clock['slide-right'].begin,2));
 if(f>=clock['wave-left-to-right'].begin)wave(f);
}
function wave(f){
 const a=clock["wave-left-to-right"];
 // The title and the lead dot travel together before the signal unfolds.
 const origin=1380-1234*seq(f,clock['slide-right'].begin,124)-445*E(f,136,150);
 const tip=origin+1411*E(f,116,a.end)+445*E(f,136,150)-1270*(1-(1-seq(f,135,183)**1.55)**4);
 const amp=cue.network.amplitude*(1-.65*E(f,145,175));
 c.save();c.globalAlpha=E(f,a.begin,a.begin+3)*(1-E(f,241,269))*(1-E(f,168,173)+E(f,226,231));
 glow(origin,540,80,"21,51,255",.63);
 dot(origin,540,10,"#3455ff");
 for(let j=0;j<2;j++){
  c.beginPath();
  for(let i=0;i<=320;i++){
   const t=i/320,x=origin+(tip-origin)*t,u=(t-.56+.14*E(f,131,150))/.24;
   const y=540+amp*sin(t*TAU*(5.2-j*.4)-f*.25+j)*Math.exp(-u*u)*E(i,0,17)*(1-E(i,285,320))*E(f,116,129);
   c.lineTo(x,y)
  }
  c.strokeStyle=j?"#96a4ce88":"#dbeaff";c.lineWidth=j?1.7:3;c.stroke()
 }
 const dock=E(f,134,139);
 glow(tip,540,82,"22,54,255",.66*dock);
 dot(tip,540,10*dock,"#4264ff");dot(tip,540,3*dock,"#d1f6ff");
 c.restore();return tip
}
function icon(i,emphasis){
 stroke(["M-23 -15h46v30h-46z M-23 -15L0 3L23 -15","M-22 0h44 M0 -22Q-20 0 0 22Q20 0 0 -22 M-22 -8h44 M-22 8h44","M-23 -17h46v34h-46zM-22 12l18 -15l9 9l8 -6l10 11","M-22 -16h44v32h-44z M-9 -6l-7 6l7 6 M9 -6l7 6l-7 6 M-4 9l8 -18","M-22 -17h44v34h-44z M-22 -6h44 M-13 -23v10 M13 -23v10","M0 -21v21l12 6"][i],"#dbe7fd",1.9+.35*emphasis);
 if(i===1||i===5){c.beginPath();c.arc(0,0,22,0,TAU);c.stroke()}
}
function orbitTrails(t){
 if(t<=258||t>=281)return;
 const mix=E(t,258,265),white=E(t,266,273);
 for(let i=0;i<6;i++){
  const {x,y,phase,radius,length,width,opacity}=AISStage.ring(t,i,cue.iris.turn);
  place(960,540,1,phase,()=>{
   c.lineCap="round";
   for(let j=4;j>=0;j--){
    c.beginPath();c.arc(0,0,radius,-length*(1+j*.21),0);
    c.lineWidth=width*(1-.12*j);
    c.strokeStyle=j?"rgba(43,141,255,.24)":"#70e1ff";
    c.stroke()
   }
   c.globalAlpha*=white;c.strokeStyle="#fff4e8";c.stroke()
  },mix*opacity);
  glow(x,y,54+28*mix,"62,157,255",.54*mix*opacity);
  dot(x,y,(7+5*mix)*opacity*mix,"white")
 }
}
const cables=[];
function links(f){
 block(0,0,1920,1080,ink);
 const converge=E(displayFrame,243,258),ox=wave(f);
 const nodes=[[600,193],[989,344],[589,781],[1040,747],[1460,349],[1577,886]];
 const {labels}=copy;
 const zoom=E(f,165,177)*(1-E(f,214,228));
 const lower=E(f,186,190),right=E(f,200,205);
 const z=1+(1.02-.57*right)*zoom;
 const dx=zoom*(960-z*(778+114*lower+557*right+1.1*(f-180))),dy=zoom*(540-z*(241+520*lower-189*right));
 const p=1-E(f,237,254);
 c.save();c.translate(dx,dy);c.scale(z,z);c.globalAlpha=p;
 glow(ox,540,98,"38,48,255",.54*(1-zoom));
 const shape=[
  [475,487,410,193,600,193],
  [535,503,637,344,989,344],
  [490,579,487,781,589,781],
  [540,570,735,747,1040,747],
  [678,125,994,1040,1460,349],
  [825,399,778,1077,1577,886]
 ];
 const landing=clock['node-0'].contact;
 for(let i=0;i<6;i++){
  const u=E(f,clock['node-'+i].begin,landing);
  if(!u)continue;
  if(!cables[i]){
   const d="M287 540 C"+shape[i].join(" ");
   const curve=document.createElementNS("http://www.w3.org/2000/svg","path");
   curve.setAttribute("d",d);
   cables[i]={path:new Path2D(d),length:curve.getTotalLength(),curve};
  }
  const {path,length,curve}=cables[i],front=u*length;
  c.save();c.translate(ox-287,0);c.lineWidth=3;c.strokeStyle="#c8d2eb";
  // At contact draw the whole path, independent of SVG length rounding.
  c.setLineDash(u===1?[]:[front,length+50]);c.stroke(path);
  const signal=.12*E(f,157+i*2,176+i*4)*(1-E(f,212+i*3,239));
  if(signal>0){
   const pos=curve.getPointAtLength(front*seq(f,157+i*2,213+i*4));
   glow(pos.x,pos.y,144,"50,102,255",.79*signal);
   dot(pos.x,pos.y,8*signal,"#cdf8ff")
  }
  if(u<1){
   c.lineWidth=4;c.strokeStyle="#f4fbff";c.setLineDash([Math.min(front,46),length+50]);
   c.lineDashOffset=-Math.max(0,front-46);c.stroke(path)
  }
  c.restore();
 }
 c.restore();
 glow(ox*z+dx,540*z+dy,105,"46,86,255",.44*p);
 dot(ox*z+dx,540*z+dy,9*p,"#81adff");
 orbitTrails(displayFrame);
 nodes.forEach(([x,y],i)=>{
  const t=pop(f,landing),head=AISStage.ring(displayFrame,i);
  const X=(x+ox-287)*z+dx,Y=y*z+dy;
  const emphasis=AISStage.pairFocus(f,i),enlarge=1+.1*emphasis;
  place(X+(head.x-X)*converge,Y+(head.y-Y)*converge,z,0,()=>{
   glow(0,0,14,"102,156,255");dot(0,0,6+sin(f*.22+i),"white");
   const side=i===2?1:-1;
   const limit=Math.min(300,1920-x-90);
   c.font="500 27px 'Segoe UI', Arial";
   // Zoom a pair without moving the cable end or cropping its label at the right edge.
   const left=i>=4&&(x+1.79*(50+c.measureText(labels[i]).width)>1920-direction.project.safe);
   const offset=side*(i===0?54:i===4?42:64);
   const width=Math.min(limit,c.measureText(labels[i]).width);
   const clearance=Math.min(X-(left?38+width:38)*z*enlarge,1920-X-(left?38:38+width)*z*enlarge,Y+offset*z-28*z*enlarge,1080-Y-offset*z-28*z*enlarge);
   place(0,offset-side*36*(1-t),(.45+.55*t)*enlarge,0,()=>{
    // Focus changes stroke weight and size, leaving the interior transparent.
    c.save();c.beginPath();c.rect(-30,-32,60*E(f,landing,landing+6),64);c.clip();
    place(0,0,.7+.3*t,0,()=>icon(i,emphasis));c.restore();
    const words=labels[i].split(" ");
    const reveal=landing+5+Math.floor(i/2)*3+i%2*2;
    const count=Math.ceil(words.length*seq(f,reveal,reveal+6));
    if(count)fitted(words.slice(0,count).join(" "),left?-38:38,-2+14*(1-out(f,reveal,reveal+6)),limit,27,"white",500,left?"right":"left")
   },clamp(t)*E(clearance,48,88)*(1-E(f,233+i*2,247+i*2))*(i<4?1-right*zoom:1))
  },f<landing?0:1-E(displayFrame,258,263))
 })
}
function aperture(f){
 const t=displayFrame,u=E(t,268,276),reveal=E(t,304,307);
 const pupil=track("iris","pupil"),outer=track("iris","outer"),middle=track("iris","middle");
 block(0,0,1920,1080,ink);
 const base=stops(c.createRadialGradient(960,540,0,960,540,1250),["#fff6ee","#ecdcd4","#cbbab6"]);
 place(0,0,1,0,()=>block(0,0,1920,1080,base),u);
 // Let the moving glass tint the space between rims as the aperture opens.
 const glass=E(t,300,305)*(1-E(t,306,310));
 if(glass)place(0,0,1,0,()=>dot(960,540,outer,
  stops(c.createRadialGradient(960,540,pupil*.7,960,540,outer),
   ["#17246e","#699ee9","#98deff","#3851bd"])),.4*glass);
 orbitTrails(t);
 inspection?.layer(c,"lens",960,540,pupil);
 const rim=(radius,width,fade,turn,id)=>{
  if(radius-width>1130||fade<=0)return;
  place(960,540,1,turn,()=>{
   const r=radius-width/2;
   if(id)inspection?.layer(c,id,0,0,r);
   const band=stops(c.createConicGradient(0,0,0),["#2338ff","#1beeff","#215aff","#162aff","#54edff","#2338ff"]);
   const speed=E(t,298,305)*(1-E(t,316,323));
   if(speed>0)c.filter="blur("+(speed*12*width/1920)+"px)";
   c.shadowColor="#173ebd55";c.shadowBlur=23;
   c.beginPath();c.arc(0,0,r,0,TAU);c.strokeStyle=band;c.lineWidth=width;c.stroke();
   c.shadowBlur=0;
   const edge=c.createRadialGradient(0,0,r-width*.6,0,0,r+width*.6);
   dot(0,0,r+width*.6,stops(edge,["#071aa900","#1224ce59","#b4ffff40","#06129842","#071aa900"]))
  },fade)
 };
 const spin=(t-270)*.057;
 rim(outer+120*E(t,310,318),72+128*E(t,294,306),E(t,274,280),spin,"rim");
 rim(middle+190*E(t,317,326),105+130*E(t,303,310),E(t,294,300),spin+1.9);
 const thickness=115+130*E(t,306,312);
 // Let the inner edge carry the reveal, without a second trailing outline.
 rim(pupil+thickness,thickness,E(t,302,307),-spin,"inner");
 if(pupil<1160){
  const edge=c.createRadialGradient(960,540,pupil*.45,960,540,pupil);
  const lens=stops(edge,["#f9eee8","#eddfda","#e6d9df","#d5d4e4"]);
  dot(960,540,pupil,ink);
  if(reveal>0)place(0,0,1,0,()=>dot(960,540,pupil,lens),reveal)
 }
 place(960,536+life(1).drift,.86+.14*out(f,274,290),0,()=>label(studio?"В одной студии":"Всё связано.",0,0,45,reveal>.5?ink:"white",600,"center"),E(f,272,283)*(1-E(f,319,329)));
 const star=pop(f,clock.star.begin,cue.iris.star)*(1-E(f,clock.aperture.begin,clock.star.end));
 if(star>0)place(960,410,star,(1-star)*1.8+f*.02,()=>{
  glow(0,0,105,"92,178,255",.52);
  c.fillStyle="white";c.fill(new Path2D("M0 -66 Q5 -5 54 0 Q5 5 0 66 Q-5 5 -54 0 Q-5 -5 0 -66"))
 });
 if(t>321){
  const amount=E(t,321,344)*(1-E(t,361,379));
  place(960,540,1+.06*E(t,327,374),0,()=>{
   block(-960,-540,1920,1080,"#25365b10");
   const h=E(t,324,346),v=E(t,328,354);
   for(let j=-5;j<=5;j++){
    block(-960*h,83+166*j,1920*h,2,"#3e519724");
    block(83+166*j,-540*v,2,1080*v,"#3e519724")
   }
   for(const x of [-249,249])for(const y of [-83,83]){
    block(x-9,y,20,2,"#425cbd88");block(x,y-9,2,20,"#425cbd88")
   }
  },amount)
 }
 if(f>=332){
  const name=client?.brand??"AIS",k=out(f,331,353);
  place(960,540,.88+.12*k,0,()=>{
   for(const y of [-83,83])block(-468,y,936*k,2,"#d9d3c7");
   fitted(name.slice(0,Math.max(1,Math.ceil(seq(f,332,349)*name.length))),0,-2,864,123,ink,700)
  },E(f,332,339)*(1-E(displayFrame,370,379)))
 }
}
function beach(){
 block(0,0,1920,1080,sky("#1d719c","#83b2c4","#e8c1aa","#91b7c3"));
 haze(46,102);
 const rand=random(456);
 for(let i=0;i<4;i++){
 c.beginPath();c.moveTo(950,703);for(let x=970;x<=1925;x+=5)c.lineTo(x,700-(x-950)*(.11+.035*i)*(1+sin(x*.01+i)*.31)-rand()*6);c.lineTo(1920,740);c.fillStyle=["#b6dadd","#7cbac7","#65adc1","#529aac"][i];c.fill()
 }
 block(0,712,1920,368,stops(c.createLinearGradient(0,710,0,1080),["#488da3","#21c9d6","#99edea","#e9fcfa"]));
 for(let j=0;j<8000;j++){
  const y=rand();block(rand()*1920,713+350*y,2+rand()*53*(.4+y),rand()*2.9,"#effffc33")
 }
 for(let i=0;i<3;i++){
  c.beginPath();for(let x=0;x<=1930;x+=4)c.lineTo(x,810+x*.21+19*sin(x*.006)+rand()*12+i*25);
  c.lineTo(1930,1080);c.lineTo(0,1080);c.fillStyle=["#efffff9e","#fff1d2","#f1d2ab"][i];c.fill()
 }
 for(let j=0;j<9;j++)place(-23,6, .4+rand()*.48,-.36+j*.22,()=>{
  for(let k=0;k<117;k++){
   let x=k*6, y=x*x*.00032;
   stroke("M"+x+" "+y+"q45 45 76 "+((25+130*sin(k/117*Math.PI)+rand()*42)*(k%2?1:-1)),["#155b4c","#227056","#477949","#135846"][Math.floor(rand()*4)],4+rand()*6)
  }
 })
}
const designs=[
 ["РИТМ","#fa214b","#320c12"],["ЛЕТО","#ffe02d","#1e1612"],["ПУТЬ","#0d1530","#ffc99c"],["МОРЕ","#0764fc","#6bf4ca"],["ЗАВТРА","#241a43","#fd6adc"],["СВЕТ","#f8b86b","#c72120"],
 ["ВОЛНА","#191631","#ffedca"],["ТЕПЛО","#e84c25","#fbf1a4"],["ТЕНИ","#06254e","#48afff"],["ПОЛЁТ","#ff4884","#ffe738"],["БЕРЕГ","#142951","#eae6f3"],["ЛЕС","#f3ac04","#28161c"]];
function poster(j){
 inspection?.layer(c,"card"+j,0,222);
 const [title,bg,fg]=designs[j];
 c.save();clipRect("poster-"+j,-144,0,288,445);block(-144,0,288,445,bg);
 // Broad motifs remain legible as the sheets cross at speed.
 const orbit=cue.prompt.style==="story";
 c.save();
 const inkAlpha=c.globalAlpha;
 for(let i=0;i<(orbit?4:9);i++){
  if(orbit)c.globalAlpha=inkAlpha*(.52-.08*i);
  switch(j%4){
   case 0: dot(50,320,210-i*23,i%2?bg:fg);break;
   case 1: place(-65,280,1,i*.43,()=>block(0,-19,320,38,fg));break;
   case 2: stroke("M-154 "+(110+i*40)+"q114 120 175 24t129 -16",fg,19);break;
   case 3: block(-140+i*36,190+63*sin(i*.72),22,314,fg);break;
  }
 }
 c.restore();
 const tag=campaign?client.nodes[j%6].toUpperCase():title;
 if(orbit){
  glow(64,222,269,"255,234,198",.38);
  place(0,252,1,-Math.PI/2,()=>text(tag,0,0,Math.min(96,444/tag.length),fg,900,"center","Arial Narrow"));
 }else text(tag,0,52,Math.min(77,343/tag.length),fg,900,"center","Arial Narrow");
 text("КОЛЛЕКЦИЯ   •   "+String(j+1).padStart(2,"0"),0,orbit?66:94,orbit?21:14,fg,700);
 restoreMask()
}
function submit(x,y){
 const hover=E(frame,414,425)*(1-E(frame,440,450));
 const touch=E(frame,clock.press.begin,clock.press.contact)*(1-E(frame,clock.press.contact,clock.press.end));
 const ripple=out(frame,clock.ripple.begin,clock.ripple.end);
 glow(x,y,108,"34,100,255",hover*.52);
 if(ripple>0&&ripple<1){
  c.save();c.globalAlpha*=1-E(frame,437,458);c.lineWidth=7-5*ripple;
  c.strokeStyle="#356afb";c.beginPath();c.arc(x,y,48+ripple*195,0,TAU);c.stroke();c.restore()
 }
 c.save();c.scale(1+.1*hover-.24*touch,1+.1*hover-.24*touch);
 dot(x,y,direction.tokens.radius.inner,blue);stroke("M"+x+" "+(y+19)+"v-38l-15 15m15 -15l15 15","white",4);
 c.restore();
 place(125*(1-hover)+17,130*(1-hover)+24,1-.16*touch,-.25,()=>{
  const pointer=new Path2D("M0 0 L1 40 L10 31 L18 48 L27 43 L19 27 L33 26 Z");
  c.fillStyle="#fff";c.fill(pointer);c.strokeStyle=ink;c.lineWidth=2;c.stroke(pointer)
 },hover)
}
function gallery(f){
 const q=out(f,373,389), z=track("prompt","zoom");
 block(0,0,1920,1080,paper);
 place(960,540,1.08-.08*q+z*1.67,0,()=>{
  // Land on the centre of the submit glyph before the press and keep its pivot.
  c.translate(-960-479*z-86*E(f,414,430),-540-45*z);
  inspection?.layer(c,"viewport");
  const pull=E(f,372,403);
  c.drawImage(plate("sea",beach),-150+145*pull,-56+50*pull,2130-145*pull,1200-80*pull);
  block(0,0,1920,1080,"rgba(255,230,212,"+(.06+.46*z)+")");
  glow(260+510*E(f,418,431),200,880,"255,210,168",.37*(1-E(f,425,431)));
  // Ease out of the picture into the type reveal as the posters clear the lens.
  block(0,0,1920,1080,"rgba(244,251,255,"+(.31*E(displayFrame,480,492))+")");
  const b=life(1),detail=life(2);
  place(960,379+44*(1-b.arrive)+b.drift,.965+.035*b.arrive,0,()=>fitted(board.shots[4].caption,0,0,1370,76,"#0f2234",700),b.arrive*(1-E(displayFrame,404,413)));
  place(960,585+70*(1-detail.arrive),.92+.08*detail.arrive,0,()=>{
  c.translate(-960,-585);
  block(322,518,1276,134,"#fffaf696",direction.tokens.radius.outer);
  const ready=E(displayFrame,398,413)*(1-E(displayFrame,414,425));
  glow(1525,585,192,"52,111,255",.68*ready);
  if(ready>0){
   c.beginPath();c.arc(1525,585,51+13*ready,-Math.PI/2,TAU*ready-Math.PI/2);
   c.lineWidth=4;c.strokeStyle="#315af2";c.stroke()
  }
  text("+",393,582,49,"#243341");
  const entry=board.shots[5].caption;
  const typed=AISStage.typed(entry,displayFrame);
  c.save();clipRect("entry",433,537,781,88,true);
  place(0,0,1,0,()=>{if(typed)fitted(typed,450,582,726,35,"#172032",500,"left");
  },1-E(displayFrame,409,413));
  restoreMask();
  text("16 : 9  ⌄",1315,580,27,"#35475e");
  stroke("M1430 570v11a14 14 0 0 1 -28 0v-11m14 26v14m-7 0h14 M1410 566v14a6 6 0 0 0 12 0v-14a6 6 0 0 0 -12 0","#203049",2);
  if(displayFrame<430)place(1525,585,1-.08*E(f,424,430),0,()=>submit(0,0))
  },detail.arrive*(1-E(displayFrame,430,440)))
 },q);
 if(displayFrame<430)return;
 const x=960,y=540;
 const stage=cue.prompt.style,orbit=stage==="story";
 const open=E(displayFrame,432,455);
 const mist=E(displayFrame,429,438)*(1-E(displayFrame,448,458));
 glow(1270-540*mist,590,1150,"16,85,191",.54*mist);
 glow(1500,540,750,"19,157,255",E(displayFrame,433,441)*(1-open));
 dot(x,y,1150*open,sky("#105da9","#eaddce","#1499df"));
 glow(x,y,778,"255,247,237",open);
 const camera=AISStage.camera(stage,displayFrame,track("prompt","spread"),track("prompt","spin"));
 // Unfold from the right and separate the poster tips on the way out.
 const unfurl=orbit?E(displayFrame,438,447):1;
 movingLayer(camera.shutter,()=>place(x,y,camera.scale,camera.angle,()=>{
  inspection?.layer(c,"fan");
  for(let j=0;j<12;j++){
   const pose=AISStage.card(stage,displayFrame,j,board.clock.cards.contact);
   if(orbit&&pose.alpha===0)continue; // Do not cast shadows before entry or after exit.
   const offset=orbit?(1-unfurl)*j*Math.PI/48:0;
   const reach=orbit?1+.1*E(displayFrame,474,489):1;
   const dx=reach*(pose.x*cos(offset)-pose.y*sin(offset));
   const dy=reach*(pose.x*sin(offset)+pose.y*cos(offset));
   place(dx,dy,pose.scale*(orbit ? .94+.06*E(displayFrame,436,447) : 1),pose.angle+offset,()=>{
    if(pose.mask){
     c.save();clipRect("unveil-"+j,pose.mask.x,0,pose.mask.width,445,true)
    }
    c.shadowBlur=51;c.shadowColor=orbit?"rgba(0,0,0,"+(.53*pose.alpha)+")":"#0008";
    block(-144,0,288,445,"#15152c");c.shadowBlur=0;poster(j);
    const sheen=c.createLinearGradient(-144,0,144,445);
    block(-144,0,288,445,stops(sheen,["#00072d44","#0e052049","#020a31aa"]));
    glow(12,240,290,"18,110,255",.78*(1-E(displayFrame,440+j*.65,447+j*.65)));
    glow(0,390,315,"255,169,74",.52*E(displayFrame,446,454)*(1-E(displayFrame,470,481))*(.5+.5*cos(j*2.7+displayFrame*.37)))
    if(pose.mask)restoreMask();
   },pose.alpha)
  }
 }));
 const lift=camera.lift;
 glow(x,y,530,"255,232,198",.38*E(f,438,452)*(1-E(f,465,479)));
 place(x,y+24*E(displayFrame,467,473)*(1-lift)-650*lift,(2.46-.64*E(f,429,441))*(1-.38*lift),TAU*camera.turn,()=>{
  inspection?.layer(c,"submit");submit(0,0)
 },camera.submitAlpha);
 if(f>477){
  const k=out(f,477,491);
  const exit=E(f,490,506);
  // The last poster casts a travelling reflection over the title.
  if(orbit&&displayFrame<506)glow(1800-1760*k,800-510*k,720,"255,157,92",.38*(1-exit));
  glow(1120-480*exit,520,840,"70,154,255",.54*E(f,488,496)*(1-E(f,496,504)));
  if(studio){
   for(let i=0;i<5;i++){
    const u=pop(f,484+i*1.6),a=E(f,484+i*1.6,488+i*1.6)*(1-E(f,496,503));
    place(960+(i-2)*56,666-28*exit,u,0,()=>block(-20,-4,40,8,["#2154cb","#6830c4","#dd3672","#f68a28","#18a29c"][i],4),a)
   }
  }

 }
}
function woods(){
 const rand=random(402);
 block(0,0,1920,1080,sky("#b9d1c9","#95bbae","#326456"));haze(643,122);
 for(let j=0;j<7;j++){
  for(let i=0;i<144;i++){
   let x=rand()*2000-40, bottom=240+156*j+120*sin(j*4+x*.004), h=(rand()*.7+.31)*(262+j*78);
   const color=["#99b6ab","#82a597","#6d9686","#537f70","#2b6555","#214b41","#092e29"][j];
   block(x-1,bottom-h,2,h,color);
   for(let k=0;k<53;k++){
    let a=k/50,y=bottom-h+a*h,r=(a*.16+.008)*h*(.5+rand()*.5);
    c.beginPath();c.moveTo(x,y-h*.09);c.lineTo(x+r,y+rand()*.05*h);c.lineTo(x-r,y+rand()*.05*h);c.fillStyle=color;c.fill()
   }
  }
  glow(630,210+j*116,672,"195,215,212",.43);glow(1360,210+j*130,576,"194,211,198",.35)
 }
}
function cube(f){
 const points=[], a=.59+(f-641)*.023;
 for(let i=-16;i<=16;i++)for(let j=-16;j<=16;j++)for(let m=0;m<3;m++){
  let [x,y,z]=[[i,-16,j],[i,j,16],[16,i,j]][m];
  let X=x*cos(a)-z*sin(a),Z=z*cos(a)+x*sin(a);
  points.push([X*7.7,y*7+Z*3.2,Z*.9-y*.43])
 }
 points.sort((a,b)=>a[2]-b[2]);
 glow(0,0,248,"27,35,255",.36);
 for(const [x,y,z] of points)dot(x,y,1.8+z*.035,"hsl("+(235+y*.24)+" 100% "+(58+z*.7)+"%)")
}
function sheetPose(f){
 const t=displayFrame,enter=out(f,501,519),rack=1-E(f,511,551);
 const y0=track("check","sheetY"),scale=track("check","magnification"),first=1-E(t,546,555);
 const center=y0+(540+(1-enter)*122-y0)*first+26*E(t,547,559)*(1-E(t,559,566));
 const z=scale+(.88+.14*enter+.16*rack-scale)*first+.028*E(t,540,559)*(1-E(t,560,574));
 return {enter,rack,center,z}
}
function transferTitle(f){
 const t=displayFrame;
 if(t<=477||t>=519)return;
 const title=campaign?client.cta:studio?"Ваш стиль":"За секунды";
 const parts=AISStage.fragments(title),k=out(t,477,491),target=sheetPose(f);
 c.save();c.font="600 74px 'Segoe UI', Arial";
 const sizes=parts.map(s=>c.measureText(s).width),gap=title.includes(" ")?c.measureText(" ").width:0;
 const width=sizes.reduce((a,b)=>a+b,0)+(parts.length-1)*gap,fit=Math.min(1,465/width);
 glow(960,548,402,"255,255,255",.88*k*(1-E(t,493,505)));
 let x=-width/2,index=0;
 const letters=AISStage.letters(title).length;
 const emphasis=studio?1+.24*(1-E(t,488,496)):1;
 for(const [i,part] of parts.entries()){
  const w=sizes[i],state=AISStage.transfer(t,i);
  const side=i-(parts.length-1)/2;
  const fromX=960+(x+w/2)*fit*emphasis*(1+.16*state.split)+side*(38*state.split);
  const fromY=548+65*(1-k)-26*state.split;
  const destX=960-524*target.z,destY=target.center-264*target.z;
  const px=fromX+(destX-fromX)*state.move;
  const py=fromY+(destY-fromY)*state.move-(110+side*35)*state.lift;
  place(px,py,state.scale*emphasis,-.1*state.lift,()=>{
   const pad=14*state.fill*(gap?1:state.split);
   block(-w*fit/2-pad,-46,w*fit+2*pad,92,"rgba(255,108,159,"+state.fill+")",8);
   c.scale(fit,fit);
   let gx=-w/2;
   if(t>=496){
    // Protect the complete word while it is held. During transfer it is a moving accent.
    if(t<=501)label(part,0,0,74,ink,600,"center");
    else text(part,0,0,74,ink,600,"center");
    return;
   }
   for(const ch of AISStage.letters(part)){
    const at=477+6*index/Math.max(1,letters-1),u=E(t,at,at+4);
    place(gx,38*(1-u),1,0,()=>text(ch,0,0,74,ink,600,"left"),u);
    gx+=c.measureText(ch).width;index++
   }
  },k*state.fade);
  x+=w+gap;
  if(parts.length>1&&title.includes(" "))index++;
 }
 c.restore()
}
function editor(f){
 const t=displayFrame;
 const {enter,rack,center,z}=sheetPose(f),push=E(t,562,575)-E(t,618,632);
 block(0,0,1920,1080,"#bbd2bd");
 place(960,540,1.17-.16*enter+cue.build.rack*rack+cue.check.push*push,0,()=>{
  inspection?.layer(c,"forest");c.drawImage(plate("wood",woods),-960,-540)
 },out(f,495,514)*(.89+.11*E(t,535,555)));
 const repair=campaign?null:AISStage.repair(t,board.repairLine??[copy.editorLines(1)[9],copy.editorLines(0)[9]]);
 const failed=campaign?0:E(t,563,576)*(1-E(t,610,620));
 block(0,0,1920,1080,"rgba(244,0,60,"+failed*.83+")");
 const rowAlpha=(v,pad)=>E(Math.min(center+z*v,1080-center-z*v),pad*z,pad*z+87);
 const panel=enter;
 if(t<555){
  const scan=seq(t,510,555);
  glow(216+1380*scan,670-340*scan,505,"134,209,255",.56*sin(scan*Math.PI));
 }
 const pan=E(t,550,598)*(1-E(t,608,657));
 place(960+cue.check.pan*pan,center,z,0,()=>{
  inspection?.layer(c,"sheet");
  c.save(); c.globalAlpha*=clamp(enter*.68);c.scale(1.42,1);glow(0,0,1031,"0,6,36",1);glow(-116,0,874,"0,6,30",1);c.restore();
  block(-670,-415,1340,830,"#0b1128ee",30);
  for(let i=0;i<3;i++)dot(-628+i*24,-375,7,["#fd625d","#ffbf41","#39d57a"][i]);
  place(0,0,1,0,()=>fitted(campaign?client.brand:studio?"AIS   /   Очередь рендера":"Сборка сцены",-529,-350,490,30,"#dbf7ff",600,"left"),rowAlpha(-350,26));
  block(-529,-308,424*(1-push),2,"#8faaad");
  const lines=copy.editorLines(0);
  if(repair)lines[9]=repair.text;
  // Zoom the code inside the fixed window, anchored to the failing line.
  const focus=campaign?0:push;
  if(failed>0){
   const search=E(t,576,607);
   glow(-480+376*search,-248+380*search,408,"255,36,74",.26*failed);
  }
  for(let j=0;j<lines.length;j++){
   let y=-264+44*j+(j-9)*4*focus,k=out(f,507+j*3,507+j*3+cue.build.rows)*rowAlpha(y,22);
   place(0,0,1,0,()=>text(String(j+1),-586,y,19,"#8192b6",400,"right","Consolas"),k);
   if(!lines[j])continue;
   const fail=j===9&&repair?.failed;const shade=fail?"#ff244d":"#1cec89";
   let g=c.createLinearGradient(-547,0,-103,0);g.addColorStop(0,shade+"68");g.addColorStop(1,shade+"00");
   const run=E(t,585,613);
   const sweep=repair?k*(.42+.58*E(t,558+j,567+j))*(1-E(t,630,642)):k;
   if(fail)place(0,0,1,0,()=>{
    glow(-547+480*run,y,280,"255,36,74",.72);
    block(-547,y+18,480*run,3,"#ff7755")
   },k*run);
   place(0,0,1,0,()=>block(-547,y-20,542*k*(j===9&&t>=613&&repair?repair.fill:sweep),41,g),.36+.64*push);
   if(fail)place(0,0,1,0,()=>{
    block(-548,y-20,555,40,"#761531",7);block(-548,y-19,5,38,"#ff6c65");
    block(-540,y-18,160+90*run,36,g)
   },k);
   const size=23+(studio?6:1)*focus,editing=repair?.state==="editing"&&fail;
   const line=lines[j].slice(0,Math.ceil(lines[j].length*seq(f,507+j*3,507+j*3+cue.build.rows)));
   const color=fail?"#fff2dc":["#ffc7f3","#b0eff9","#d4d0ff","#d0fad7"][j%4];
   place(-32*(1-k),0,1,0,()=>{
    if(!editing){label(line,-524,y,size,color,500,"left","Consolas");return}
    // Measure the exact face. Splitting ink must not split the protected text box.
    c.font="500 "+size+"px 'Consolas', Arial";
    const prefix=line.slice(0,repair.cursor),typed=prefix.slice(repair.first);
    const cell=c.measureText("0").width,x=-524+c.measureText(prefix).width;
    glow(x,y,65,"255,231,247",.76);
    block(x-cell,y-18,cell,36,"#ffffff4d",3);
    block(x,y-18,cell+1,36,"#fff9f3",3);
    label(line,-524,y,size,color,500,"left","Consolas");
    if(typed)text(typed,-524+c.measureText(prefix.slice(0,repair.first)).width,y,size,"#54ffc2",500,"left","Consolas");
    text(line[repair.cursor],x,y,size,ink,500,"left","Consolas")
   },k);
   const hit=fail?pop(t,570):j===9&&!campaign?pop(t,612,.28):1;
   if(k>.85&&t>555+j*1.6)place(46,y,E(k,.85,1)*hit*E(t,555+j*1.6,560+j*1.6),0,()=>label(fail?"×":"✓",0,0,27,shade,700,"center"))
  }
  const reveal=E(f,644,662);
  const progress=repair?repair.progress:seq(t,515,652);
  place(332,0,1,0,()=>{
   if(repair?.failed){
    glow(0,0,195,"255,42,69",.42);
    // The failed source line is the focus; the wireframe is a secondary cue.
    stroke("M0 -88L82 -46V46L0 88L-82 46V-46Z M-82 -46L0 -4L82 -46 M0 -4V88","#d64865",5);
    text("ERROR",0,121,30,"#ffced3",700,"center");
    return;
   }
   const angle=-Math.PI/2+progress*TAU;
   glow(0,0,276,"32,132,255",.18);
   c.beginPath();c.arc(0,0,179,0,TAU);c.strokeStyle="#2e3853";c.lineWidth=7;c.stroke();
   c.beginPath();c.arc(0,0,179,-Math.PI/2,angle);c.strokeStyle=failed>.6?"#fe9a77":"#6dceff";c.lineCap="round";c.stroke();
   glow(179*cos(angle),179*sin(angle),75,"73,184,255",.68-.45*failed);
   dot(179*cos(angle),179*sin(angle),9,"#dffcff");
   place(0,0,1,0,()=>text(Math.round(100*progress)+"%",0,0,52,"#f2faff",600,"center"),1-E(t,634,643))
  },repair?E(t,563,568)*(1-E(t,644,651)):E(t,516,533)*(1-E(t,612,634)));
  place(332-34*reveal,4-15*reveal,1.16*(repair?E(t,626,650):out(f,615,647))+.18*reveal,-.12*reveal,()=>{
   glow(0,0,340,"72,175,255",.54*reveal);
   inspection?.layer(c,"cube");cube(f)
  },repair?E(t,631,644):E(f,611,636));
  place(0,0,1,0,()=>{dot(-524,346,7,"#39e999");text(campaign?client.brand:studio?"AIS    /    Remotion    /    1920 × 1080    /    30 fps":"Путешествие   /   30 кадров в секунду",-501,345,19,"#e3f6ff",400,"left")},E(f,533,546)*(1-push))
 },panel);
 // The editor remains visible until the paper transition.
 const close=.14*E(t,657,667)+.74*E(t,667,671)+.12*E(t,670,675);
 if(close>0){
  place(0,0,1,0,()=>block(0,0,1920,1080,"#e0cbbc"),close)
 }
}
 const {genealogy}=copy;
function leaf(color){
 c.fillStyle=color;c.beginPath();c.moveTo(0,0);c.bezierCurveTo(8,-16,28,-14,46,-7);c.bezierCurveTo(31,4,10,9,0,0);c.fill();
 stroke("M1 0Q19 -4 39 -6","#fff7",.9)
}
function twig(x,y,u,v,r,t,offset,endRadius=1){
 if(t<=0)return;
 const dx=u-x,dy=v-y,len=Math.hypot(dx,dy)||1;
 const grain=(x+y)*.09;
 // The leading section is always a pointed shoot. Mature sections inherit
 // the next joint's diameter, so joins never pop in as separate discs.
 const point=(p,edge)=>{
  const width=(r+(endRadius-r)*p)*(.53+.025*sin(17*p+grain))*(1-(1-t)*Math.pow(p/t,4));
  const dist=p*(1-p)*(offset*2+len*.095*sin(p*8+grain)+len*.018*sin(p*22))+edge*width;
  return [x+dx*p-dy*dist/len,y+dy*p+dx*dist/len]
 };
 for(const [a,b,color] of [[-1,1,"#482f29"],[-.83,-.45,"#623933"],[-.71,-.64,"#906050"],[.45,.94,"#3a2225"]]){
  c.beginPath();for(let i=0;i<=26;i++)c.lineTo(...point(i*t/26,a));
  for(let i=26;i>=0;i--)c.lineTo(...point(i*t/26,b));
  c.closePath();c.fillStyle=color;c.fill()
 }
}
function tree(f){
 const end=E(frame,823,839);
 block(0,0,1920,1080,"#edddd0");
 glow(913,488,1132,"255,245,225",.48);
 glow(960,540,1320,"255,255,255",.78*E(f,708,720)*(1-E(f,720,733)));
 // Keep branch silhouettes during the sky reveal. Paint the entire canopy first.
 // Leave room for the first labels, then widen gently as the trunk grows.
 const rand=random(55),s=.88*E(f,691,733)+.12*E(f,738,772);
 const breeze=E(f,754,805);
 const zoom=1.34-.381*s+.038*breeze+.018*E(f,793,825),px=960-25*(1-s)+cue.tree.wind*breeze*sin(f*.07),py=540+8*breeze*cos(f*.075);
 const root=[232,889];
 const wind=.009*breeze*sin((f-756)*.08);
 place(px,py,zoom,wind,()=>{
  c.translate(-960,-540);
  const tags=[];
  const mist=E(f,769,801);
  glow(1650,600,805,"191,218,87",.4*mist);
  glow(82,880,640,"177,211,61",.36*mist);
  // Move labels, foliage and branch endpoints in the same camera space.
  if(f<722){
   const drift=E(f,675,693)+.14*E(f,693,707)+1.4*E(f,707,722);
   for(let j=0;j<30;j++){
    const a=TAU*j*.382+drift,r=190+rand()*820+980*E(f,704,722);
    const depth=(1+sin(a+j*1.72))*.5;
    const alpha=E(f,675+j*.35,687+j*.35)*(1-E(f,706,721));
    place(960+r*cos(a),540+r*.55*sin(a),.62+1.24*depth,0,()=>{
     const blur=(1-depth)*5;
     c.filter=blur<.001?"none":"blur("+blur+"px)";
     dot(-10,0,6,"#d88323");text(genealogy[j],0,0,29,"#492a23",600,"left")
    },alpha*(.3+.7*depth))
   }
  }
  // Each attachment is an actual point of the parent skeleton. Buds and
  // captions share this transform, including the final drift and exit.
  const bud=clock.trunk.begin;
  const joint=(x,y,time,r)=>({x,y,time,r});
  function grow(parent,x,y,len,r,bend){
   const duration=Math.hypot(x-parent.x,y-parent.y)/68;
   const time=parent.time+duration;
   const t=seq(f,parent.time,time);
   const maturity=E(f,time-1,time+4);
   const endRadius=r*maturity;
   twig(parent.x,parent.y,x,y,Math.min(parent.r,r*1.52)*E(f,parent.time-1,parent.time+4),t,bend,endRadius);
   if(t===1)dot(x,y,endRadius*.52,"#482f29");
   return joint(x,y,time,r)
  }
  const base=grow(joint(-40,1100,bud,78),...root,4,58,-6);
  const a=grow(base,445,650,4,49,-22),b=grow(a,759,475,5,39,34);
  const d=grow(b,1070,365,5,29,-20),e=grow(d,1370,299,5,19,24);
  const g=grow(a,544,411,4,27,-26),h=grow(b,849,249,4,26,-32);
  const l=grow(base,376,773,3,44,16),m=grow(l,708,727,6,33,-29);
  const o=grow(m,968,629,4,26,12),q=grow(o,1253,598,5,17,28);
  const u=grow(l,626,901,5,29,25),v=grow(u,938,888,5,20,-28);
  const w=grow(v,1219,942,5,15,12);
  const left=grow(base,266,678,3,20,12),top=grow(d,1182,204,3,18,-20);
  const mid=grow(o,1205,493,4,15,-9),low=grow(m,986,769,5,18,8);
  const right=grow(e,1511,227,3,12,16);
  const tips=[
   [left,126,595],[left,290,507],[g,388,333],[g,545,245],[g,646,367],[h,759,124],
   [h,965,144],[h,932,269],[top,1140,99],[top,1329,149],[right,1516,129],[right,1651,197],
   [e,1618,313],[e,1476,407],[mid,1278,413],[mid,1427,479],[q,1578,540],[q,1612,620],
   [q,1391,660],[low,1267,726],[low,1301,814],[m,753,608],[u,627,815],[v,909,803],
   [v,1040,851],[w,1502,907],[w,1334,987],[u,826,987],[l,483,692],[g,592,454]
  ];
  for(const [n,[parent,X,Y]] of tips.entries()){
   const len=Math.hypot(X-parent.x,Y-parent.y);
   const t=seq(f,parent.time,parent.time+Math.max(3,len/54));
   twig(parent.x,parent.y,X,Y,Math.min(parent.r*.59,11)*E(f,parent.time,parent.time+3),t,n%2?18:-22);
   tags.push([n,X,Y,clock["tree-labels"].begin+(n*7%5)*4]);
   if(n%3===0)continue;
   const bloom=E(f,770+n%11,788+n%11);
   const angle=Math.atan2(Y-parent.y,X-parent.x)+(n%2?1:-1)*1.12;
   const k=.17+.065*(n%5);
   const bend=k*(1-k)*((n%2?18:-22)*2+len*.095*sin(k*8+(parent.x+parent.y)*.09)+len*.018*sin(k*22+(parent.x+parent.y)*.09));
   const bx=parent.x+(X-parent.x)*k-(Y-parent.y)*bend/len;
   const by=parent.y+(Y-parent.y)*k+(X-parent.x)*bend/len;
   place(bx,by,bloom*(.83+.47*sin(n*5)**2),angle+.12*sin(f*.13+n),()=>{
    if(n%4===1){
     for(let k=0;k<5;k++)dot(12*cos(k*TAU/5),12*sin(k*TAU/5),10,"#fff1e9");
     dot(0,0,6,"#e99a46")
    }else{
     leaf(n%2?"#66772c":"#476531");
     if(n%4===2)place(3,0,.75,-1.23,()=>leaf("#899339"))
    }
   },bloom)
  }
  for(let i=0;i<10;i++){
   const t=seq(f,771+i*1.6,832+i*.6),a=i*2.39;
   place(75+((i*437)%1720)+83*sin(a+t*3),-48+t*1168,.55+.34*sin(a),a+t*5,()=>leaf(i%2?"#6f873e":"#ae9338"),.58*sin(t*Math.PI))
  }
  for(const [n,X,Y,reveal] of tags){
   const t=out(f,reveal,reveal+7);
   const offset=1-t;
   place(X+(n%3===1?18*offset:0),Y+(n%3===0?16:-8)*offset,.9+.1*t,0,()=>{
    dot(0,0,6,"#dd821d");
    fitted(genealogy[n],12,-1,155,27,"#372521",600,"left")
   },t)
  }
  place(149,956,1,-.65,()=>{
   fitted(campaign?client.brand:studio?"AIS":"Проект",0,0,152,42,"#fff1db",800)
  },E(f,bud,bud+4));
 });
 if(end>0){
  c.save();c.beginPath();c.rect(1920*(1-end),0,1920,1080);c.clip();
  c.translate(1920*(1-end),0);finish(f,true);c.restore()
 }
}
function bouquet(seed,back){
 const rand=random(seed);
 function branch(x,y,a,l,depth){
  let x2=x+l*cos(a),y2=y+l*sin(a);
  stroke("M"+x+" "+y+"Q"+(x+.68*l*cos(a-.18))+" "+(y+.53*l*sin(a))+" "+x2+" "+y2,back?"#828b64":"#4f4b24",depth*1.48+1);
  if(depth>0){
   branch(x2,y2,a-.41+rand()*.48,l*(.52+rand()*.34),depth-1);
   branch(x2,y2,a+.2+rand()*.64,l*(.51+rand()*.34),depth-1)
  }
  if(depth<=1){
   for(let i=0;i<8;i++){
    let t=rand(),z=rand()*.65+.22;
    place(x+t*(x2-x),y+t*(y2-y),z,a+(i%2?1:-1)*rand()*1.14,()=>leaf(rand()<.4?"#778436":"#496239"))
   }
   for(let k=0;k<5;k++){
    let u=x2+rand()*33-16,v=y2+rand()*22-11;
    for(let i=0;i<5;i++)dot(u+5*cos(i*1.26),v+5*sin(i*1.26),rand()*4+2,["#fec8c5","#fffceb","#fff2e4","#f69b98"][Math.floor(rand()*4)]);
    dot(u,v,2,"#fdb435")
   }
  }
 }
 for(let i=0;i<23;i++)branch(i*104-90,1237+55*sin(i*.75),rand()*.65-2.03,64+rand()*132,3)
}
function finish(f,backgroundOnly=false){
 const t=out(f,805,846),hold=f;
 const gust=E(f,928,942)*(1-E(f,942,962))+.19*E(f,872,886)*(1-E(f,886,903))
  -.16*E(f,919,929)*(1-E(f,929,942));
 block(0,0,1920,1080,sky("#285b9d","#4381c4","#94beeb"));
 c.save();c.globalAlpha*=.25;c.drawImage(plate("haze",()=>haze(163,111)),-24+sin(f*.022)*19,0,1980,1080);c.restore();
 place(960,540+26*gust,1.035+.026*gust,.012*sin(f*.049),()=>{
  c.filter="blur(4px)";
  c.drawImage(plate("b",()=>bouquet(522,true)),-974+18*sin(hold*.053)-32*gust,-585+(1-t)*344+9*sin(hold*.037));c.filter="none";
  c.drawImage(plate("front",()=>bouquet(721,false)),-963+24*sin(hold*.066)+42*gust,-514+(1-t)*470+5*sin(hold*.045))
 });
 if(backgroundOnly)return;
 if(client){
 const {stages}=copy;
  if(reference){
    place(949,538+19*(1-out(frame,836,845)),1,0,()=>label(studio?"От идеи до":"Место для",0,0,62,"white",600,"right"),E(frame,836,843)*(1-E(frame,933,936)));
  }
  stages.forEach((value,i)=>{
   const at=[clock.typography.begin,870,904][i],end=[870,904,clock.signature.begin][i];
   if(frame<at||frame>=end)return;
   const enter=out(frame,at,at+5),leave=E(frame,end-3,end);
   place(reference?972:960,538+(1-enter)*cue.final.travel-27*leave,.94+.06*enter,0,()=>{
    c.shadowColor="#102d59";c.shadowBlur=15;
    if(reference)label(value,0,0,62,"#0b245c",700,"left");else fitted(value,0,0,1450,72,"white",600)
   },enter*(1-leave))
  });
  const a=out(frame,934,942);
  place(960,490+56*(1-a),.62+.38*a,cue.final.tilt*(1-a),()=>{
   for(let j=0;j<3;j++){
    c.save();c.rotate(j*TAU/3);c.lineWidth=11;c.lineCap="round";
    c.strokeStyle="white";c.beginPath();c.arc(0,-37,43,-1.47,Math.PI*1.12*a-1.47);c.stroke();c.restore()
   }
  },a);
  const letters=AISStage.letters(client.brand);
  const title=letters.slice(0,Math.ceil(letters.length*seq(frame,935,955))).join("");
  if(title)place(960,644+40*(1-out(frame,937,947)),1,0,()=>fitted(title,0,0,1150,72,"white",700),E(frame,936,945));
  if(campaign&&client.host)place(960,728,1,0,()=>fitted(client.host,0,0,1170,36,ink),E(frame,942,955));
  return
 }
 const words=board.shots[8].caption.replace(/[.]$/,"").split(" ");
 const sizes=words.map((word,i)=>{c.font=(i===words.length-1?700:600)+" 92px 'Segoe UI', Arial";return c.measureText(word+(i===words.length-1?".":"")).width});
 let x=(1920-sizes.reduce((u,v)=>u+v,0)-23*(words.length-1))/2;
 const y=447+life(1).drift;
 words.forEach((word,i)=>{
  const at=[842,857,872,887][i]??887, t=out(frame,at,at+16),w=sizes[i],last=i===words.length-1;
  c.save();clipRect("word-"+i,x-7,y-76,w+15,145,frame<at+16);
  place(x,y+100*(1-t),1,0,()=>{
   label(word+(last?".":""),0,0,92,last?"#092e7b":"#102743",last?700:600);
  },t);restoreMask();
  if(last)block(x,y+62,w*E(frame,896,912),5,"#1741aa",2.5);
  x+=w+23
 })
}
const scenes=[title,title,links,aperture,gallery,editor,editor,tree,finish];
function draw(f){
 displayFrame=f;
 f=board.sourceFrame?.[f]??f;
 frame=f;protectedText=[];
 const i=direction.scenes.findIndex(s=>f<s.end);
 scene=direction.scenes[i];
 const time=f;
 // Discard any prior clip, path and drawing state on random access.
 c.reset();
 c.save();c.scale(width/1920,width/1920);
 if(i<=2){scenes[i](f)}else if(i===4){
  aperture(356+Math.min(10,f-360));
  // Two soft fronts lead the aperture. Keep the centre clear for the typed line.
  const approach=E(displayFrame,360,377),fog=E(displayFrame,360,365)*(1-E(displayFrame,376,386));
  glow(930-640*approach,380,1120,"67,157,251",(.16+.27*approach)*fog);
  glow(1130+460*approach,726,986,"84,176,242",(.17+.22*approach)*fog);
  const radius=1280*E(displayFrame,373,384);
  c.save();c.beginPath();c.arc(960,540,radius,0,TAU);c.clip();
  inspection?.push(c,"gallery",[960,540,radius],displayFrame<385);
  gallery(time);restoreMask();
  if(f>=502)place(0,0,1,0,()=>editor(f),E(f,502,514))
 }else if(i===5){
  if(f<514){gallery(505);place(0,0,1,0,()=>editor(f),E(f,502,514))}else editor(f)
 }else if(i===8&&time<840)tree(time);
 else scenes[i](time);
 // Composite above both scenes so the title never cross-fades with itself.
 if(i===4||i===5)transferTitle(time);
 c.drawImage(plate("grain",noise),0,0);c.restore()
}
async function send(canvas,i){
 const blob=await new Promise(r=>canvas.toBlob(r,"image/jpeg",.97));
 const r=await fetch(location.href,{method:"POST",body:blob,headers:{"X-Frame":i}});
 if(!r.ok)throw Error(i)
}
async function render(sheet){
 await document.fonts.ready;
 if(audit){
   const proof=[];
   for(let i=0;i<board.frames;i++){
    draw(i);if(scene.evidence.frame===i&&!protectedText.length)throw Error("empty proof frame "+i);proof.push([i,scene.id,protectedText.length])
   }
   if(seen.size!==direction.scenes.length)throw Error("missing labels "+[...seen].join(","));
   for(const i of [897,745,530,457,333,220,110,48]){
    draw(i);const first=el.toDataURL();draw(i+1);draw(i);
    if(el.toDataURL()!==first)throw Error("random access "+i)
   }
   await fetch(location.href,{method:"POST",headers:{"X-Frame":"audit"},body:JSON.stringify(proof)});return
 }
 if(sheet){
  const grid=document.createElement("canvas");grid.width=1600;grid.height=1125;
  const g=grid.getContext("2d");g.imageSmoothingQuality="high";
  [62,102,180,228,286,315,400,434,469,519,540,582,643,705,795,825,836,846,877,946].forEach((f,i)=>{
   draw(f);g.drawImage(el,i%4*400,Math.floor(i/4)*225,400,225)
  });
  return send(grid,0)
 }
 for(let i=0;i<board.frames;i++){draw(i);await send(el,i)}
}
let inspection=null;
function inspect(f){
 if(!Number.isInteger(f)||f<0||f>=board.frames)throw RangeError("Invalid frame "+f);
 inspection=globalThis.filmGeometry(f,width,direction.scenes.find(s=>f<s.end),direction.project.safe);
 try{
  draw(f);
  return inspection.result
 }finally{inspection=null}
}
return {draw,render,inspect};
};
