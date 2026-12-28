import test from "node:test";
import assert from "node:assert/strict";
import {compile} from "./film.mjs";
import {plan} from "./brief.mjs";
import {directScenes} from "./director.mjs";

const {pages}=plan(compile({brand:"Brand",labels:["One","Two","Three"],product:"Paper",cta:"Buy now",seed:2,accent:"#123456"}));

test("direction is reproducible JSON and preserves every action and cut",()=>{
 const copy=structuredClone(pages);
 const draft=directScenes(copy);
 assert.deepEqual(copy,pages);
 assert.deepEqual(JSON.parse(JSON.stringify(draft)),directScenes(pages));
 assert.equal(draft.status,"UNREVIEWED");
 assert.equal(draft.scenes.length,pages.length);
 assert.equal(draft.joins.length,pages.length-1);
 for(const [i,s] of draft.scenes.entries()){
  const source=pages[i].items.filter(a=>a.kind==="action");
  assert.deepEqual(s.actions.map(a=>a.id),source.map(a=>a.id));
  assert.equal(s.actions.filter(a=>a.role==="primary").length,1);
  assert.deepEqual(s.entry,draft.joins[i-1]??null);
  assert.deepEqual(s.exit,draft.joins[i]??null);
  if(s.exit)assert.deepEqual(s.exit.frames,[s.end-1,s.end]);
  assert.equal(s.rhythm.measured,false);
 }
});
test("contact follows the cue, speech limits sound, unknown actions stay reviewable",()=>{
 const copy=structuredClone(pages);
 const prompt=copy.find(p=>p.id==="prompt");
 const scene=()=>directScenes(copy).scenes.find(p=>p.id==="prompt");
 const primary=()=>scene().actions.find(a=>a.role==="primary");
 assert.equal(primary().technique,"button press");
 prompt.cue.frame=398;
 assert.equal(primary().technique,"cursor typing");
 prompt.items.push({kind:"speech",start:398,end:399,goal:"secret"});
 assert.equal(scene().rhythm.speechAtContact,true);
 assert.ok(!JSON.stringify(scene()).includes("secret"));
 prompt.items.find(a=>a.id==="input").id="unknown";
 assert.equal(primary().review,true);
});
test("rejects gaps, wrong destination, malformed contact and out-of-range cues",()=>{
 for(const change of [
  p=>p[1].start++,p=>p[0].items.find(a=>a.kind==="join").to="bad",
  p=>p[0].items.find(a=>a.kind==="action").contact=-1,
  p=>p[0].cue.frame=p[0].end
 ]){
  const copy=structuredClone(pages);
  change(copy);
  assert.throws(()=>directScenes(copy),/Invalid/);
 }
});
