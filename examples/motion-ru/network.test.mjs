import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {runInNewContext} from "node:vm";
import {masterClock} from "./actions.mjs";

// Trace the actual painter without a browser. Only the network's axis-aligned
// transforms are needed. Positions compare in design pixels, not SVG units.
const read=name=>readFileSync(new URL(name,import.meta.url),"utf8");
const direction=JSON.parse(read("direction.json")),clock=masterClock(direction);
const contact=clock["node-0"].contact;
function trace(frame,client=null){
 const words=[];
 const lines=[],dots=[],masks=[],fills=[],icons=[],stack=[];
 let pose={x:0,y:0,s:1},dash=[],arc,rect,mask;
 const pos=(x,y)=>[pose.x+pose.s*x,pose.y+pose.s*y];
 const c={
  reset(){this.globalAlpha=1},save(){stack.push([pose,dash,this.globalAlpha,mask])},
  restore(){[pose,dash,this.globalAlpha,mask]=stack.pop()},
  translate(x,y){const [X,Y]=pos(x,y);pose={...pose,x:X,y:Y}},
  scale(s){pose={...pose,s:pose.s*s}},rotate(){},
  getTransform:()=>({transformPoint:({x,y})=>{const [X,Y]=pos(x,y);return {x:X,y:Y}}}),
  measureText:()=>({width:60,actualBoundingBoxLeft:0,actualBoundingBoxRight:60,
   actualBoundingBoxAscent:10,actualBoundingBoxDescent:10}),
  setLineDash(d){dash=d},moveTo(){},lineTo(){},beginPath(){arc=null;rect=null},clip(){mask=rect},
  rect(x,y,w){rect=[x,x+w]},arc(x,y,r){arc=[x,y,r]},
  createRadialGradient:()=>({addColorStop(){}}),createLinearGradient:()=>({addColorStop(){}}),transform(){},
  fill(){
   if(this.globalAlpha<=0)return;
   const [x,y,r]=arc;
   if(this.fillStyle==="white")dots.push(pos(x,y));
   else fills.push([...pos(x,y),pose.s*r])
  },
  fillRect(x,y,w,h){fills.push([...pos(x+w/2,y+h/2),Math.min(w,h)*pose.s/2])},
  stroke(path){
   if(!path)return;
   if(!path.d.startsWith("M287 540 C")){
    masks.push(mask);
    if(this.globalAlpha>0)icons.push(pos(0,0));
    return
   }
   if(this.lineWidth===3)lines.push({end:pos(...path.d.split(" ").slice(-2).map(Number)),dash})
  },
  createImageData:()=>({data:[]}),putImageData(){},drawImage(){},fillText(word){words.push(word)}
 };
 const canvas={getContext:()=>c};
 const env={AISStage,Path2D:class{constructor(d){this.d=d}},document:{
  createElement:()=>canvas,createElementNS:()=>({setAttribute(){},getTotalLength:()=>1000,
   getPointAtLength:()=>({x:287,y:540})})
 }};
 runInNewContext(read("scenes.js"),env);
 env.createFilmPainter(canvas,{fps:30,clock},direction,1920,false,client).draw(frame);
 return {lines,dots,masks,fills,icons,words}
}
test("studio title never paints transparent glyphs before their individual contacts",()=>{
 for(const [f,n] of [[0,0],[25,0],[42,0],[45,1],[49,2],[54,3]]){
  assert.deepEqual(trace(f,{reference:true,studio:true}).words,["Так","много","идей"].slice(0,n));
 }
});
test("six independently growing cables land with their white endpoints on the common contact",()=>{
 const before=trace(contact-1),land=trace(contact);
 assert.equal(before.lines.length,6);
 assert.equal(new Set(before.lines.map(l=>l.dash[0])).size,6);
 assert.ok(before.lines.every(l=>l.dash[0]>0&&l.dash[0]<1000));
 assert.equal(before.dots.length,0);
 assert.equal(land.lines.length,6);
 assert.equal(land.dots.length,6);
 land.lines.forEach(({end,dash},i)=>{
  assert.ok(!dash.length||dash[0]>=1000);
  assert.ok(Math.hypot(end[0]-land.dots[i][0],end[1]-land.dots[i][1])<.001)
 })
});
test("all six icons reveal left to right with no local paint behind focused strokes",()=>{
 for(const d of [0,3,6]){
  const {masks}=trace(contact+d);
  assert.equal(masks.length,6);
  for(const [left,right] of masks){assert.equal(left,-30);assert.equal(right,-30+d*10)}
 }
 for(const [frame,pair] of [[181,0],[196,2],[212,4],[232,0]]){
  const {icons,fills}=trace(frame);
  const {dots}=trace(frame);
  assert.equal(icons.length,frame===232?6:2);
  for(let j=0;j<2;j++){
   const [x,y]=icons[j];
   assert.ok(Math.abs(x-dots[pair+j][0])<1&&x>60&&x<1860&&y>60&&y<1020);
  }
  for(const [x,y] of icons)assert.ok(!fills.some(([a,b,r])=>r>20&&Math.hypot(a-x,b-y)<20),
   "background behind icon at "+frame)
 }
});
