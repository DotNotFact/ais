import {jobs} from "./jobs.mjs";
// Local CPU fixture. No dependencies from npm, no model server.
import {spawn, execFileSync} from "node:child_process";
import {createServer} from "node:http";
import {randomBytes} from "node:crypto";
import {existsSync, readFileSync, writeFileSync, mkdirSync, mkdtempSync, rmSync} from "node:fs";
import {join, dirname} from "node:path";
import {fileURLToPath} from "node:url";
import {tmpdir} from "node:os";
import {once} from "node:events";
import assert from "node:assert/strict";
import {soundtrack} from "./score.mjs";
import {masterClock} from "./actions.mjs";

const here = dirname(fileURLToPath(import.meta.url));
process.chdir(here);
const direction=JSON.parse(readFileSync("direction.json","utf8"));
const orders=jobs(direction);
assert.equal(direction.project.production,"preview","Demo renderer only produces previews");
const mode=process.argv[2] || "sheet";
assert(["sheet","preview","proof","audit"].includes(mode), "sheet | preview | proof");
const browser = process.env.AIS_CHROME || [
    join(process.env.ProgramFiles || "", "Google/Chrome/Application/chrome.exe"),
    join(process.env["ProgramFiles(x86)"] || "", "Microsoft/Edge/Application/msedge.exe"),
    "/usr/bin/chromium", "/usr/bin/google-chrome"].find(existsSync);
assert(browser && existsSync(browser), "Set AIS_CHROME to a local Chromium executable");
const exe = process.env.AIS_CLI || "../../target/release/ais"+(process.platform==="win32"?".exe":"");
const plan=JSON.parse(execFileSync(exe,["motion-plan","АИС","Что создадим сегодня?","Ролик о путешествии к морю","От идеи до кадра"],{encoding:"utf8"}));
assert.deepEqual(plan.composition,[1920,1080]);
assert.equal(plan.frames,968);
assert.equal(plan.fps,30);
plan.clock=masterClock(direction);
plan.shots.forEach((shot,i)=>Object.assign(shot,{start:direction.scenes[i].start,end:direction.scenes[i].end}));
assert(plan.shots.every((s,i)=>s.start===(i?plan.shots[i-1].end:0)));
const audit=mode==="audit",sheet=mode==="sheet", size=audit?640:mode==="preview"?1280:1920;
mkdirSync("checks",{recursive:true});
writeFileSync("checks/jobs.json",JSON.stringify(orders,null,2));
const target="checks/score-"+mode+(sheet?".jpg":".mp4");
if(!sheet) assert(!existsSync(target), "Move the existing test output before rendering again");
const token="/"+randomBytes(20).toString("hex");
const script=readFileSync("staging.js","utf8")+"\n"+readFileSync("scenes.js","utf8");
assert(!/Math\.random\s*\(|setTimeout\s*\(|@keyframes|(?:animation|transition)\s*:/.test(script),"Non-seekable animation");
assert.equal(direction.project.frames,plan.frames);
assert.equal(direction.project.fps,plan.fps);
assert.equal(direction.scenes.length,plan.shots.length);
assert.deepEqual(direction.scenes.map(s=>s.transition.kind),["underline","point","orbit","iris","lens","push","seed","canopy","hold"]);
assert.equal(direction.audio.voice,"off","Set up and approve a separate voice stem before rendering");
const doc='<!doctype html><meta charset="utf-8"><canvas></canvas><script>const audit='+audit+';const direction='+JSON.stringify(direction).replaceAll('<','\\u003c')+';const board='+JSON.stringify(plan)+';const width='+size+';\n'+script+
'\nglobalThis.createFilmPainter(document.querySelector("canvas"),board,direction,width,audit).render('+JSON.stringify(sheet)+').catch(e=>fetch(location.href,{method:"POST",body:String(e)}))</script>';
let encode, chrome, count=0, watchdog, clean;
const profile=mkdtempSync(join(tmpdir(),"ais-check-"));
const server=createServer(async(req,res)=>{
    try{
        if(req.url!==token){res.writeHead(404).end();return}
        if(req.method==="GET"){res.writeHead(200,{"content-type":"text/html; charset=utf-8"}).end(doc);return}
        assert.equal(req.method,"POST");
        if(!req.headers["x-frame"]){let why="";for await(const part of req)why+=part.toString().slice(0,180);throw Error(why.slice(0,180))}
        if(!audit)assert.equal(req.headers["x-frame"],String(count));
        const parts=[];let total=0;
        for await(const part of req){total+=part.length;assert(total<6_000_000);parts.push(part)}
        const image=Buffer.concat(parts);
        if(audit){
            const proof=JSON.parse(image);assert.equal(proof.length,plan.frames);
            assert(proof.every(([i],n)=>i===n));writeFileSync("checks/layout.json",image);
            count=proof.length;res.end("ok");clean();return
        }
        assert.equal(image.readUInt16BE(),0xffd8);
        if(sheet) writeFileSync(target,image);
        else if(!encode.stdin.write(image)) await once(encode.stdin,"drain");
        if(++count%120===0)console.log("frames",count);
        res.end("ok");
        if(count===(sheet?1:plan.frames)){
            if(sheet)clean();
            else encode.stdin.end();
        }
    }catch(error){res.writeHead(500).end();clean(error)}
});
try{
    server.listen(0,"127.0.0.1");await once(server,"listening");
    await new Promise((ok,fail)=>{
        clean=error=>error?fail(error):ok();
        watchdog=setTimeout(()=>fail(Error("Timed out at frame "+count)),300000);
        if(!sheet&&!audit){
            const wav=join(profile,"foley.wav");
            writeFileSync(wav,soundtrack({...plan,shots:direction.scenes},direction));
            encode=spawn("ffmpeg",["-loglevel","error","-n","-f","image2pipe","-framerate",String(plan.fps),"-c:v","mjpeg","-i","pipe:0","-i",wav,"-filter:a","volume=3.0dB,alimiter=limit=0.71:level=0:latency=1","-ar","48000","-c:a","aac","-b:a","160k","-vf","scale=in_range=full:out_range=tv:out_color_matrix=bt709","-c:v","libx264","-threads","5","-preset","veryfast","-crf","16","-pix_fmt","yuv420p","-colorspace","bt709","-color_trc","bt709","-color_primaries","bt709","-movflags","+faststart",target],{windowsHide:true,stdio:["pipe","ignore","inherit"]});
            encode.on("error",fail);encode.stdin.on("error",fail);
            encode.on("close",code=>code===0&&count===plan.frames?ok():fail(Error("FFmpeg exit "+code)));
        }
        chrome=spawn(browser,["--headless","--disable-gpu","--disable-extensions","--disable-background-networking","--no-first-run","--no-default-browser-check","--user-data-dir="+profile,"http://127.0.0.1:"+server.address().port+token],{windowsHide:true,stdio:"ignore"});
        chrome.on("error",fail);chrome.on("exit",()=>fail(Error("Unexpected Chromium exit")));
    });
    console.log("OK",audit?"checks/layout.json":target,count);
}finally{
    clearTimeout(watchdog);
    server.close();server.closeAllConnections();
    if(encode?.exitCode===null)encode.kill();
    if(chrome?.exitCode===null){const exited=once(chrome,"exit");chrome.kill();await exited}
    // Only the fresh browser profile created above belongs to this process.
    if(dirname(profile)===tmpdir())for(let retry=0;retry<8;retry++){
        // Windows sometimes releases child process locks after the Chromium host exits.
        await new Promise(resolve=>setTimeout(resolve,300*(retry+1)));
        try {rmSync(profile,{recursive:true,force:true});break}
        catch(error){if(retry===7)throw error}
    }
}
