import test from "node:test";
import assert from "node:assert/strict";
import {prepare} from "./film.mjs";
import {plan} from "./brief.mjs";
import {failures,repairTasks} from "./performance.mjs";
import {audioReport} from "./audio-check.mjs";

const studio=await prepare({topic:"AIS",brief:"+ais"});
const brief=plan(studio);
const scene=id=>brief.pages.find(p=>p.id===id);
const label=text=>({text,alpha:1});

test("light hits stay on the beat without a one-frame exposure jump",()=>{
 const values=Array.from({length:8},(_,i)=>AISStage.lightEnvelope(i-3));
 assert.equal(values[0],0);
 assert.equal(values.at(-1),0);
 assert.equal(values.indexOf(Math.max(...values)),3);
 assert.ok(values[3]>.5);
 for(let i=1;i<values.length;i++){
  const delta=values[i]-values[i-1];
  assert.ok(i<=3?delta>0&&delta<=.25:delta<0&&delta>=-.32);
 }
});

test("small model gets one bounded window per failed scene and both cuts",()=>{
 const iris=scene("iris"),rows=[];
 const metric={id:"iris",start:iris.start,end:iris.end,flags:["direction"],
  spans:[{start:306,end:315,row:1,column:3,drift:.37}]};
 const tasks=repairTasks(brief,rows,[metric]);
 const task=tasks.find(t=>t.scene==="iris");
 assert.deepEqual([task.first,task.last,task.region],[306,314,[1,3]]);
 assert.deepEqual(task.joins,[[269,270],[359,360]]);
 assert.ok(task.actions.some(a=>a.id==="aperture"));
 assert.equal(tasks.filter(t=>t.scene==="check").length,1);
 assert.ok(!repairTasks(brief,rows,[{...metric,start:0}]).some(t=>t.scene==="iris"));
 metric.spans[0].end=361;
 assert.equal(repairTasks(brief,rows,[metric]).find(t=>t.scene==="iris").last,359);
});

test("one-line brief generates the same four kinds of punctuation as the painter",async()=>{
 const job=await prepare({topic:"Разговорный клуб",brief:"Английский для путешествий"});
 const pages=plan(job).pages;
 const {particle}=globalThis.filmCopy(job.client);
 const words=pages.slice(0,2).flatMap(p=>p.items.filter(i=>i.kind==="copy").map(i=>i.goal));
 for(const ch of ["/","‹","›","*"]){
  assert.ok(words.includes(ch));
  assert.ok(Array.from({length:36},(_,i)=>particle(i)).includes(ch));
 }
 assert.equal(pages.find(p=>p.id==="check").requirements.length,0);
 assert.ok(pages.find(p=>p.id==="tree").requirements.length);
});

test("full turn is measured through the angle wrap, translation alone fails",()=>{
 const page=scene("prompt"),[turn]=page.requirements;
 const rows=[];
 for(let f=turn.start;f<turn.end;f++){
  const theta=2*Math.PI*(f-turn.start)/(turn.end-turn.start-1),s=Math.sin(theta),c=Math.cos(theta);
  rows[f]={motion:{submit:{matrix:[c,s,-s,c,f,500]}}};
 }
 assert.deepEqual(failures(rows,page),[]);
 rows.forEach((row,f)=>row.motion.submit.matrix=[1,0,0,1,f,500]);
 assert.ok(failures(rows,page).length);
});

test("a single label cannot stand in for a network or canopy",()=>{
 for(const id of ["network","tree"]){
  const page=scene(id),rows=[];
  for(const rule of page.requirements)for(let f=rule.start;f<rule.end;f++)
   rows[f]={labels:rule.words.map(label)};
  assert.deepEqual(failures(rows,page),[]);
  rows[page.requirements[0].start].labels.pop();
  assert.ok(failures(rows,page).length);
 }
});

test("the keyboard follows accepted characters and the visible error precedes progress",()=>{
 const rows=[],page=scene("check"),{repairLine}=studio.board;
 const frames=[];
 for(let f=580;f<637;f++){
  const state=AISStage.repair(f,repairLine);
  if(f>585&&f<613&&state.cursor>AISStage.repair(f-1,repairLine).cursor)frames.push(f);
  rows[f]={labels:(state.failed?[state.text,"×","ERROR",state.text[state.cursor]]:
   [state.text,"✓",Math.round(100*state.progress)+"%"]).map(label)};
 }
 assert.deepEqual(brief.sound.keyboard.filter(k=>k.kind==="repair").map(k=>k.frame),frames);
 assert.ok(frames.length>0);
 assert.deepEqual(failures(rows,page),[]);
 rows[612].labels.push(label("1%"));
 rows[625].labels=[label("0%")];
 assert.equal(failures(rows,page).length,2);
});

test("measured contacts reject three-frame drift, near silence and incidental level changes",()=>{
 for(const beat of ["attack","bass"]){
  const check=song=>audioReport(song,song.map(()=>-100),[],{hit:{contact:3,beat}});
  assert.equal(check([-40,-40,-40,-40,-40,-40,-5]).rejects.length,1);
  assert.deepEqual(check([-90,-90,-90,-70,-90,-90,-90]).rejects,["silent song","no attack near hit at 3"]);
  assert.equal(check([-20,-20,-20,-19.99,-20,-20,-20]).rejects.length,1);
  assert.deepEqual(check([-40,-40,-40,-40,-10,-20,-20]).rejects,[]);
 }
});
