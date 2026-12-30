import {existsSync,readFileSync,createReadStream} from "node:fs";
import {createHash} from "node:crypto";
import {join} from "node:path";
import {compile,prepare} from "./film.mjs";
import {plan,issues,writePlan} from "./brief.mjs";
import {geometryErrors,evidenceHash} from "./release.mjs";
import {repairTasks} from "./performance.mjs";
const [mode,dir,path]=process.argv.slice(2);
if(!dir||!["plan","direct","draft","check"].includes(mode)||!path)throw Error("plan REQUEST NEW_FOLDER | direct REQUEST ANSWERS | draft JOB NEW_FOLDER | check JOB METRICS");
const load=file=>JSON.parse(readFileSync(file,"utf8"));
const job=["plan","direct"].includes(mode)?null:load(join(dir,"storyboard.json"));
const expected=plan(job?compile(job.client):await prepare(load(dir)));
if(mode==="direct"){
 const errors=issues(expected,load(path),null,true);
 console.log(JSON.stringify({status:errors.length?"REWORK":"READY_FOR_ANIMATIC",count:errors.length,items:errors},null,2));
 if(errors.length)process.exitCode=1;
}else if(mode!=="check"){
 if(existsSync(path))throw Error("Choose a new folder");
 writePlan(path,expected);
 console.log(expected.pages.map(p=>[p.id,p.items.length]));
}else{
 const metrics=load(path);
 const file=join(dir,"brief","answers.json");
 const answers=existsSync(file)?load(file):{};
 const errors=issues(expected,answers,metrics);
 if(job.revision!==expected.revision)errors.unshift("outdated storyboard");
 const hash=createHash("sha256");
 for await(const data of createReadStream(join(dir,"preview.mp4")))hash.update(data);
 const digest=hash.digest("hex");
 const geomPath=join(dir,"geometry.json");
 const geometry=existsSync(geomPath)?load(geomPath):{};
 errors.push(...geometryErrors(geometry.rows,expected));
 if(geometry.previewSha256!==digest||geometry.revision!==expected.revision)errors.push("missing or stale geometry");
 if(metrics.previewSha256!==digest||answers.previewSha256!==digest)errors.unshift("preview identity unverified");
 console.log(JSON.stringify({status:errors.length?"REWORK":"NEEDS_INDEPENDENT_REVIEW",previewSha256:digest,
  evidenceSha256:errors.length?null:evidenceHash(job,answers,metrics,geometry),
 tasks:geometry.revision===expected.revision&&geometry.previewSha256===digest&&Array.isArray(geometry.rows)?
  repairTasks(expected,geometry.rows,metrics.previewSha256===digest?metrics.scenes:[]):[],
 count:errors.length,blockers:errors.filter(x=>!x.includes("/")||x.includes("comparison")),items:errors},null,2));
 if(errors.length)process.exitCode=1;
}
