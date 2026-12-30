import test from "node:test";
import assert from "node:assert/strict";
import {parseDump,frameBytes,galleryImage} from "./chromium-report.mjs";

const dump=stdout=>parseDump({stdout,status:0});
test("distinguish launch errors, process failures and empty successful output",()=>{
 assert.throws(()=>parseDump({error:{code:"ENOENT"}}),/ENOENT/);
 assert.throws(()=>parseDump({error:{code:"ETIMEDOUT"}}),/ETIMEDOUT/);
 assert.throws(()=>parseDump({status:4294930433,stderr:"private"}),e=>
  /exit 4294930433/.test(e.message)&&!e.message.includes("private"));
 assert.throws(()=>dump("\r\n"),/exit 0, empty stdout/);
});
test("missing or incomplete DOM cannot pass as a report",()=>{
 for(const bad of ["<html></html>","<pre></pre>","<pre>{</pre>","<pre>null</pre>",
  "<pre>[]</pre>","<pre>{}</pre>"])assert.throws(()=>dump(bad),/Chromium --dump-dom/);
});
test("decode textContent once and preserve page failures",()=>{
 const {report}=dump('<pre>{"error":"A &lt; B &amp; &amp;gt;"}</pre>');
 assert.equal(report.error,"A < B & &gt;");
});
test("require exact grayscale frame count and canonical encoding",()=>{
 const bytes=Buffer.alloc(128*72,37),base=bytes.toString("base64");
 const dom="<code>"+base+"</code>";
 assert.deepEqual(frameBytes(dom,1),bytes);
 assert.throws(()=>frameBytes("",1),/missing frame/);
 assert.throws(()=>frameBytes(dom,2),/incomplete/);
 assert.throws(()=>frameBytes("<code>"+base+"!</code>",1),/malformed/);
});

test("gallery requires every numeric observation and a complete screenshot",()=>{
 const a={id:"a",jumps:[0,52],distances:[],delta:[]};
 const b={id:"b",jumps:[1,2],distances:[5],delta:[0,0,0,0]};
 const check=(row,image="")=>galleryImage({results:[a,row],image},["a","b"]);
 for(const patch of [{id:"a"},{jumps:null},{delta:[]},{delta:[0,0,0,1]},
                     {distances:[NaN]},{distances:[4]},{jumps:[1,53]}]){
  assert.throws(()=>check({...b,...patch}),/metrics/);
 }
 assert.throws(()=>check({id:"b"}),/metrics/);
 assert.throws(()=>check(b),/PNG/);
 assert.throws(()=>check(b,"YWJj"),/PNG/);
});

test("gallery accepts a full-size PNG and rejects a cut data chunk",async()=>{
 const {crc32,deflateSync}=await import("node:zlib");
 const chunk=(type,data)=>{
  const bytes=Buffer.alloc(data.length+12);
  bytes.writeUInt32BE(data.length);
  bytes.write(type,4);
  data.copy(bytes,8);
  bytes.writeUInt32BE(crc32(bytes.subarray(4,-4)),bytes.length-4);
  return bytes;
 };
 const header=Buffer.from("000005e8000004100806000000","hex");
 const pixels=deflateSync(Buffer.alloc(1040*(1512*4+1)));
 const png=Buffer.concat([Buffer.from("89504e470d0a1a0a","hex"),chunk("IHDR",header),
  chunk("IDAT",pixels),chunk("IEND",Buffer.alloc(0))]);
 const results=[{id:"a",jumps:[3,7],distances:[],delta:[]}];
 const read=bytes=>galleryImage({results,image:bytes.toString("base64")},["a"]);
 assert.deepEqual(read(png),png);
 assert.throws(()=>read(Buffer.concat([png.subarray(0,40),png.subarray(45)])),/PNG/);
});
