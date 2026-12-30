import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync,mkdtempSync,mkdirSync,writeFileSync,existsSync,rmSync} from "node:fs";
import {spawnSync} from "node:child_process";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
import {speechGuide} from "./audio-production/speech.mjs";

test("stress is local to the occurrence, never inferred from spelling alone",()=>{
 const rows=[["Замок и замок.",10,30],["За́мок.",40,60]];
 assert.match(speechGuide(rows)[0].note,/омограф/i);
 const guide=speechGuide(rows,{"10":"За́мок и замо́к."});
 assert.equal(guide[0].reading,"За́мок и замо́к.");
 assert.equal(guide[0].note,"");
 assert.equal(rows[0][0],"Замок и замок.");
 assert.equal(guide[1].reading,"За́мок.");
});

test("reject script drift, conflicting stress, invalid marks and stale frames",()=>{
 for(const bad of ["За́мка.","З́амок.","За́мо́к.","За́́мок.","Замок.́"])
  assert.throws(()=>speechGuide([["Замок.",10,30]],{10:bad}));
 assert.throws(()=>speechGuide([["За́мок.",10,30]],{10:"Замо́к."}));
 assert.throws(()=>speechGuide([["Замок.",10,30]],{12:"За́мок."}));
 assert.throws(()=>speechGuide([["Всё.",10,30]],{10:"Все́."}));
});

test("guidance covers both AIS timelines without editing their source",()=>{
 for(const name of ["narration-ais.json","audio-production/narration-sung-cut.json"]){
  const script=JSON.parse(readFileSync(new URL(name,import.meta.url)));
  const guide=speechGuide(script.map(({text,start,end})=>[text,start,end]));
  assert.equal(guide.filter(x=>x.note.includes("одно слово")).length,2);
  assert.equal(guide.find(x=>x.start===515).reading,"Поста́вьте сце́ны в о́чередь.");
  assert.equal(guide.find(x=>x.start===173).reading,"Всё в ра́зных о́кнах.");
 }
});

test("audition joins split phrases, keeps a blind pair separate and rejects unequal timelines",t=>{
 const root=mkdtempSync(join(tmpdir(),"ais-speech-"));
 t.after(()=>rmSync(root,{recursive:true,force:true}));
 const file=fileURLToPath(new URL("audition.mjs",import.meta.url));
 const run=(...args)=>spawnSync(process.execPath,[file,...args],{cwd:root,encoding:"utf8"});
 function job(name,start,data){
  const path=join(root,name);
  mkdirSync(join(path,"brief"),{recursive:true});
  mkdirSync(join(path,"audio"));
  for(const f of ["preview.mp4","audio/song.wav","audio/voice.wav"])writeFileSync(join(path,f),data);
  for(const [a,b] of [[start,20],[20,30]]){
   const items=[{kind:"action",id:"tap",contact:20},
    {kind:"speech",id:"speech.0.0",goal:"Замок.",start:a,end:b}];
   writeFileSync(join(path,"brief",a+"-scene.json"),JSON.stringify({items}));
  }
 }
 job("film-1",10,"one");job("film-2",11,"two");job("film-3",10,"one");job("film-4",10,"four");
 const out=join(root,"film-1");
 const first=run("film-1");
 assert.equal(first.status,0,first.stderr);
 assert.match(readFileSync(join(out,"audition.html"),"utf8"),/омограф/i);
 for(const other of ["film-2","film-3"]){
  assert.notEqual(run("film-1","--compare",other).status,0);
  assert.ok(!existsSync(join(out,"audition-pair.html")));
 }
 const pair=run("film-1","--compare","film-4");
 assert.equal(pair.status,0,pair.stderr);
 const html=readFileSync(join(out,"audition-pair.html"),"utf8");
 assert.match(html,/\.{2}\/film-4\/audio\/voice\.wav/);
 assert.match(html,/Замок\./);
 assert.ok(!html.includes("preview.mp4"));
 assert.doesNotThrow(()=>new Function(html.split("<script>")[1].split("</script>")[0]));
});
