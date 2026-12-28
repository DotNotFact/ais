import test from "node:test";
import assert from "node:assert/strict";
import "./geometry.js";

function sample(){
 const report=globalThis.filmGeometry(12,960,{id:"demo",geometry:{clearance:6}},54);
 const c={globalAlpha:1,getTransform:()=>({a:.5,b:0,c:0,d:.5,e:0,f:0}),
  measureText:()=>({actualBoundingBoxLeft:0,actualBoundingBoxRight:80,actualBoundingBoxAscent:10,actualBoundingBoxDescent:10})};
 return {report,c};
}
test("checks margins, frame and text clearance in design pixels",()=>{
 const {report,c}=sample();
 report.text(c,"first",54,64,true);
 report.text(c,"near",139,64,true);
 report.text(c,"edge",1841,900,true);
 report.text(c,"safe",53,900,true);
 assert.deepEqual(report.result.issues.map(i=>i.kind),["overlap","overflow","safe"]);
 assert.deepEqual(report.result.labels[0].box,[54,54,134,74]);
});
test("nested masks distinguish timed reveal and accidental clipping after rotation",()=>{
 const {report,c}=sample();
 report.push(c,"iris",[150,150,20],true);
 c.getTransform=()=>({a:0,b:.5,c:-.5,d:0,e:75,f:75});
 report.push(c,"panel",[0,-10,79,20],false);
 report.text(c,"title",0,0,true);
 report.pop();
 report.pop();
 report.text(c,"outside",300,0,true);
 const {issues,labels}=JSON.parse(JSON.stringify(report.result));
 assert.deepEqual(labels[0].box,[140,150,160,230]);
 assert.deepEqual(labels[0].clipped,["iris","panel"]);
 assert.deepEqual(labels[1].clipped,[]);
 assert.deepEqual(issues.map(i=>i.mask),["panel"]);
});
test("transparent text is absent and decoration is measured separately",()=>{
 const {report,c}=sample();
 report.text(c,"background",-5,10,false);
 c.globalAlpha=0;
 report.text(c,"hidden",-10,10,true);
 assert.equal(report.result.labels.length,1);
 assert.equal(report.result.labels[0].overflow,true);
 assert.deepEqual(report.result.issues,[]);
});
