// Usage: node verify.mjs checks/score-proof.mp4
import {readFileSync} from "node:fs";
import {validate} from "./contract.mjs";
import {boundary} from "./boundary.mjs";
const spec=JSON.parse(readFileSync(new URL("./direction.json",import.meta.url)));
const {frames}=validate(spec);
const {fps,width,height}=spec.project;
import {execFileSync,spawnSync} from "node:child_process";
import assert from "node:assert/strict";
import {resolve} from "node:path";

const file = resolve(process.argv[2] || "checks/score-proof.mp4");
const streams = JSON.parse(execFileSync("ffprobe", [
    "-v", "error", "-show_streams", "-of", "json", file
])).streams;
const video = streams.find(s => s.codec_type === "video");
const audio = streams.find(s => s.codec_type === "audio");
assert.equal(video.codec_name, "h264");
assert.deepEqual([video.width,video.height], [width,height]);
assert.equal(video.r_frame_rate,fps+"/1");
assert.equal(+video.nb_frames,frames);
assert.equal(audio.codec_name,"aac");
assert(Math.abs(video.duration-audio.duration)<1/fps);

const bytes=execFileSync("ffmpeg",[
    "-v","error","-xerror","-i",file,"-map","0:v:0","-vf","scale=160:90,format=gray",
    "-f","rawvideo","pipe:1"
],{maxBuffer:160*90*(frames+1)});
const step=160*90;
assert.equal(bytes.length,step*frames);
const cues=process.argv[3]?JSON.parse(process.argv[3]):spec.scenes.map(s=>s.cue.frame);
assert.equal(cues.length,spec.scenes.length);
let start=0,sceneIndex=0;
for(const {id,end,transition,cue} of spec.scenes){
    const changesAt=(from,to)=>{
        let changed=0;
        for(let i=0;i<step;i++)
            if(Math.abs(bytes[from*step+i]-bytes[to*step+i])>6)changed++;
        return changed;
    };
    const moment=cues[sceneIndex++];
    assert(Number.isInteger(moment)&&moment>=start&&moment<end,"Bad marker "+id);
    const contact=changesAt(Math.max(start,moment-4),Math.min(end-1,moment+4));
    const entrance=changesAt(start,Math.min(end-1,start+Math.round(.6*fps)));
    const outgoing=changesAt(Math.max(start,end-1-Math.round(.6*fps)),end-1);
    console.log("Gesture",id,entrance,contact,outgoing);
    assert(entrance>=10,"Frozen entrance "+id);
    assert(contact>=4,"No visual response around marker "+id);
    if(transition.kind!=="hold")assert(outgoing>=10,"Frozen exit "+id);
    if(end<spec.project.frames){
        const {max,flash,at,blank}=boundary(bytes,step,end);
        assert.equal(blank,null,"Check isolated blank frame "+blank+" near "+end);
        console.log("Boundary",end,"max luma change",max.toFixed(2),"return",flash.toFixed(4));
        assert(flash<0.10,"Check single-frame flash at "+at+" near "+end);
        if(transition.kind!=="cut")assert(max<52,"Check abrupt transition at "+end);
    }
    const first=bytes.subarray(start*step,(start+1)*step);
    const mid=Math.floor((start+end)/2);
    const middle=bytes.subarray(mid*step,(mid+1)*step);
    const changes=first.reduce((n,value,i)=>n+(Math.abs(value-middle[i])>18),0);
    assert(changes>14,"No visible change in scene beginning on frame "+start);
    console.log("Scene",start,"…",end-1,"changed sample pixels",changes);
    start=end;
}
const tail=bytes.subarray((start-1)*step);
assert(Math.max(...tail)-Math.min(...tail)>140,"Missing end card");
const pcm=execFileSync("ffmpeg",[
    "-loglevel","error","-xerror","-i",file,"-map","0:a:0","-ac","1","-ar","8000",
    "-f","s16le","pipe:1"
]);
assert(pcm.some(value=>value!==0),"Silent soundtrack");
const level=spawnSync("ffmpeg",["-hide_banner","-nostats","-i",file,"-af","ebur128=peak=true","-vn","-f","null","-"],{encoding:"utf8",maxBuffer:2e6});
assert.equal(level.status,0);
const summary=level.stderr.split("Summary:").at(-1);
const lufs=Number(/I:\s+(-?\d+\.\d+) LUFS/.exec(summary)?.[1]);
const peak=Number(/Peak:\s+(-?\d+\.\d+) dBFS/.exec(summary)?.[1]);
console.log("Mix",lufs,"LUFS",peak,"dBTP");
assert(Math.abs(lufs-spec.audio.targetLUFS)<=1,"Mix outside loudness range");
assert(peak<=spec.audio.peakLimit,"True peak exceeded");
console.log("PASS",video.width,video.height,video.nb_frames,video.duration);
