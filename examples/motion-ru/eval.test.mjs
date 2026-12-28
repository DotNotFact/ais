import test from "node:test";
import assert from "node:assert/strict";
import {evaluate,share} from "./eval.mjs";
import {execFileSync} from "node:child_process";
import {mkdtempSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
test("no path in failures, no implicit publication",()=>{
 const r=evaluate("motion","PRIVATE_DIRECTORY/user-secret.mp4");
 assert.equal(r.status,"REWORK");
 assert.throws(()=>share(r,"5",undefined,()=>assert.fail()));
 assert.throws(()=>share(r,"--help","--publish",()=>assert.fail()));
 const a=share(r,"5","--publish",(bin,args)=>[bin,...args]);
 assert.deepEqual(a.slice(0,7),["gh","issue","comment","5","--repo","DotNotFact/ais","--body"]);
 assert.ok(!a.at(-1).includes("PRIVATE_DIRECTORY"));
});
test("decode video and voice, reject silence, wrong stream and wrong AIS timeline",()=>{
 const dir=mkdtempSync(join(tmpdir(),"ais-eval-"));
 function make(name,source){
  const file=join(dir,name);
  execFileSync("ffmpeg",["-v","error","-f","lavfi","-i",source,"-t","0.3",file]);
  return file;
 }
 const clip=make("clip.mp4","testsrc2=size=128x72:rate=30");
 assert.equal(evaluate("video",clip).frames,9);
 assert.equal(evaluate("motion",clip).status,"REWORK");
 assert.equal(evaluate("voice",clip).status,"REWORK");
 assert.equal(evaluate("voice",make("mute.wav","anullsrc")).status,"REWORK");
 assert.equal(evaluate("voice",make("tone.wav","sine=frequency=480")).status,"TECHNICAL_PASS");
});
