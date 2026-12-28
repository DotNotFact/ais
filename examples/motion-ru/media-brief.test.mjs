import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {enqueueMedia,mediaPayload,mediaBrief} from "./media-brief.mjs";

const photo = JSON.parse(readFileSync(new URL("./media-example.json",import.meta.url),"utf8"));
photo.job={topic:"Керамика",recipe:"photo"};

test("submits a complete source, waiting for the owner, to AIS only",async()=>{
 const id=await enqueueMedia(photo,8191,async(url,options)=>{
  assert.equal(url,"http://127.0.0.1:8191/api/run");
  assert.equal(options.headers.Origin,"http://127.0.0.1:8191");
  assert.equal(options.method,"POST");
  assert.equal(options.redirect,"error");
  assert.deepEqual(JSON.parse(options.body),{
   topic:"Керамика",recipe:"photo",enqueue:true,count:1,mode:"raw",mediaBrief:photo
  });
  return Response.json({id:"queued"});
 });
 assert.equal(id,"queued");
 await assert.rejects(enqueueMedia(photo,8191,async()=>Response.json({id:"ask"},{status:202})),/202/);
 await assert.rejects(enqueueMedia(photo,"8191@example.com",assert.fail),/port/);
 await assert.rejects(enqueueMedia({...photo,objects:[]},8191,assert.fail),/objects/);
});

test("voice requires a separate spoken line",()=>{
 const voice={...photo,kind:"voice",job:{topic:"Текст",recipe:"voice"},
  objects:[{...photo.objects[0],identity:"бас",delivery:"чётко",mix:"тихо",time:[0,1]}]};
 assert.throws(()=>mediaPayload(voice),/job.text/);
 voice.job.text="Только эта фраза";
 assert.equal(mediaPayload(voice).mediaBrief.job.text,voice.job.text);
});

test("photo validates the envelope before any request",async()=>{
 const crossed=structuredClone(photo);
 crossed.objects[1].box[0]=.5;
 const invalid=[{...crossed,kind:["photo"]},{...photo,goal:"🫖"},{...photo,output:"АБ\u0001В"},
  {...photo,joins:[null]},{...photo,objects:[null]},{...photo,objects:[{...photo.objects[0],zones:[null]}]}];
 let posts=0;
 for(const input of invalid)await assert.rejects(enqueueMedia(input,8191,()=>{posts++}),/REWORK/);
 await assert.rejects(enqueueMedia(crossed,8191,()=>{posts++}),/overlap 1\/2/);
 assert.equal(posts,0);
});
test("photo layout shows only declared intersections and is deterministic",()=>{
 const input=structuredClone(photo);
 const docs=mediaBrief(input);
 assert.equal(docs["layout.svg"],mediaBrief(structuredClone(input))["layout.svg"]);
 assert.match(docs["layout.svg"],/data-object="1"/);
 assert.doesNotMatch(docs["layout.svg"],/data-join=/);
 input.objects[1].box[0]=.63;
 assert.doesNotThrow(()=>mediaBrief(input)); // tangent edges
 input.objects[1].box[0]=.5;
 input.joins=[{a:1,b:2,reason:"Ложка перед чашкой"}];
 const joined=mediaBrief(input);
 assert.match(joined["layout.svg"],/data-join="1-2"/);
 assert.match(joined["layout.md"],/Ложка перед чашкой/);
 assert.match(joined["002.md"],/Ложка перед чашкой/);
 assert.match(joined["001.md"],/Ложка перед чашкой/);
 assert.doesNotMatch(joined["layout.svg"],/Ложка|script|href/);
 assert.equal(mediaPayload(input).mediaBrief,input);
});

const video=JSON.parse(readFileSync(new URL("./media-video.json",import.meta.url),"utf8"));
test("video resolves half-open cuts, preserving stable card numbers and joins",()=>{
 const docs=mediaBrief(video);
 assert.match(docs["layout.md"],/\| 1…1\.5 \| 2 \| 1 \| — \| 1\/2 \|/);
 assert.match(docs["layout.md"],/\| 3…4 \| 3 \| — \| 2 \| — \|/);
 assert.match(docs["002.md"],/Волна выходит из маркера/);
 assert.match(docs["002.md"],/1…3/);
 const late=structuredClone(video);
 late.objects[2].time=[4,5];
 assert.match(mediaBrief(late)["layout.md"],/\| 3…4 \| — \| — \| 2 \| — \|/);
});
test("video blocks only simultaneous spatial overlap before submission",async()=>{
 const input={...structuredClone(video),job:{topic:"Волна",recipe:"video"}};
 delete input.joins;
 await assert.rejects(enqueueMedia(input,8191,assert.fail),/overlap 1\/2/);
 input.objects[0].box[2]=.4;
 assert.equal(mediaPayload(input).mediaBrief,input);
 input.objects[0].box[2]=.45;
 input.objects[0].time[1]=1;
 assert.equal(mediaPayload(input).mediaBrief,input);
 input.joins=video.joins;
 await assert.rejects(enqueueMedia(input,8191,assert.fail),/unused joins/);
});

const mesh=JSON.parse(readFileSync(new URL("./media-mesh.json",import.meta.url),"utf8"));
test("mesh joins stay visible on both cards and in the projection",async()=>{
 const docs=mediaBrief(mesh);
 assert.match(docs["layout.svg"],/data-join="1-2"/);
 for(const page of ["001.md","002.md"])assert.match(docs[page],/Две опоры ручки/);
 assert.match(docs["layout.md"],/проекция/i);
 assert.doesNotMatch(docs["layout.md"],/секунд/);
 const input={...structuredClone(mesh),job:{topic:"Чашка",recipe:"mesh"}};
 assert.deepEqual(mediaPayload(input).mediaBrief.objects,mesh.objects);
 delete input.objects[1].scale;
 await assert.rejects(enqueueMedia(input,8191,assert.fail),/2\/scale/);
 input.objects[1]=mesh.objects[1];
 input.joins=[];
 await assert.rejects(enqueueMedia(input,8191,assert.fail),/overlap/);
});

const speech=JSON.parse(readFileSync(new URL("./media-voice.json",import.meta.url),"utf8"));
test("Russian reading stays separate from direction and preserves pauses on the plan",async()=>{
 const docs=mediaBrief(speech);
 assert.equal(docs["speech.txt"],"Лёгкое движение. Волна растёт.");
 assert.match(docs["layout.md"],/\| 1\.4…1\.7 \| — \| — \| 1 \| — \|/);
 assert.match(docs["002.md"],/1\.7…3/);
 assert.doesNotMatch(docs["layout.md"],/камер/);
 assert.equal(mediaPayload(speech).mediaBrief.job.text,docs["speech.txt"]);
 for(const line of ["ёё",["читаем"],"???",null]){
  const input={...speech,job:{...speech.job,text:line}};
  await assert.rejects(enqueueMedia(input,8191,assert.fail),/job.text/);
 }
});

const layers=JSON.parse(readFileSync(new URL("./media-music.json",import.meta.url),"utf8"));
test("music tracks keep their IDs when an overlay is listed before the bed",async()=>{
 const docs=mediaBrief(layers);
 assert.match(docs["layout.md"],/\| 1\.5…2 \| 1 \| 2 \| — \| 1\/2 \|/);
 assert.match(docs["layout.md"],/\| 2…4 \| — \| 2 \| 1 \| — \|/);
 assert.equal(docs["speech.txt"],undefined);
 for(const page of ["001.md","002.md"])assert.match(docs[page],/Акцент звучит поверх/);
 const input={...structuredClone(layers),job:{topic:"Слои",recipe:"music"}};
 assert.deepEqual(mediaPayload(input).mediaBrief.objects,layers.objects);
 delete input.objects[1].tempo;
 await assert.rejects(enqueueMedia(input,8191,assert.fail),/2\/tempo/);
 input.objects[1]=layers.objects[1];
 input.joins=[];
 await assert.rejects(enqueueMedia(input,8191,assert.fail),/overlap/);
});
