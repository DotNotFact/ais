import test from "node:test";
import assert from "node:assert/strict";
import {parseDump,frameBytes} from "./chromium-report.mjs";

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
