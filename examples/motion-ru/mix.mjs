// Optional external narration. Reads local PCM recordings only. Never calls a provider.
import {readFileSync, lstatSync, realpathSync} from "node:fs";
import {join,resolve,dirname} from "node:path";
import {execFileSync} from "node:child_process";
import assert from "node:assert/strict";
import {fileURLToPath,pathToFileURL} from "node:url";
import {validate} from "./contract.mjs";

export function schedule(lines,project){
 let cursor=0;
 assert(Array.isArray(lines)&&lines.length,"missing narration");
 for(const {start,end,text} of lines){
  assert(Number.isSafeInteger(start)&&Number.isSafeInteger(end)&&start>=cursor&&end>start&&end<=project.frames,"invalid narration slot");
  assert(typeof text==="string"&&text.trim().length>0,"empty line");
  cursor=end;
 }
 return lines;
}
export function trimSpeech(pcm,sr,slot){
 assert(pcm.length>0&&pcm.length%2===0,"Invalid samples");
 // Trim only edge silence. Keep 65 ms before the first sound and 150 ms of tail.
 let i=0,j=pcm.length/2-1;
 while(i<=j&&Math.abs(pcm.readInt16LE(2*i))<24)i++;
 while(j>=i&&Math.abs(pcm.readInt16LE(2*j))<24)j--;
 assert(j>i,"Silent voice stem");
 const start=Math.max(0,i/sr-.065);
 const end=Math.min(pcm.length/(2*sr),(j+1)/sr+.15);
 assert(end-start<=slot,"Speech exceeds the slot, rerecord the line");
 return {start,end};
}
export function mix(folder,source,destination){
 const home=dirname(fileURLToPath(import.meta.url));
 const config=JSON.parse(readFileSync(join(home,"direction.json")));
 validate(config);
 const {project}=config;
 assert.equal(project.production,"preview","Only preview mixes are supported");
 const lines=schedule(JSON.parse(readFileSync(join(home,"narration.json"))),project);
 const dir=realpathSync(resolve(folder));
 const input=source?realpathSync(source):join(home,"checks/score-proof.mp4");
 const output=destination?resolve(destination):join(home,"checks/reading-preview.mp4");
 assert(output.endsWith(".mp4"),"Expected local MP4");
 const args=["-v","error","-nostdin","-n","-i",input];
 const graph=[];
 const streams=[];
 for(const [i,{start,end}] of lines.entries()){
  const file=join(dir,start+".wav");
  const stat=lstatSync(file);
  assert(stat.isFile()&&stat.size<20_000_000,"expected short local PCM WAV");
  const data=JSON.parse(execFileSync("ffprobe",["-v","error","-f","wav","-show_streams","-of","json",file]));
  const stream=data.streams[0];
  assert(/^pcm_/.test(stream.codec_name)&&+stream.duration>0.1,"expected PCM audio");
  const slot=(end-start)/project.fps;
  assert(+stream.duration<=slot+2,"Rerecord line "+start);
  const pcm=execFileSync("ffmpeg",["-v","error","-f","wav","-i",file,"-ar","48000","-ac","1","-f","s16le","pipe:1"],{maxBuffer:2e6});
  const clip=trimSpeech(pcm,48000,slot);
  console.log("Line",start,"length",(clip.end-clip.start).toFixed(2));
  args.push("-f","wav","-i",file);
  const delay=Math.round(start*48000/project.fps);
  graph.push("["+(i+1)+":a]aresample=48000,aformat=channel_layouts=mono,atrim=start="+clip.start+":end="+clip.end+",asetpts=PTS-STARTPTS,highpass=f=75,afade=in:d=0.012,afade=out:st="+(clip.end-clip.start-.04)+":d=0.04,adelay="+delay+"S:all=1[line"+i+"]");
  streams.push("[line"+i+"]");
 }
 const duration=project.frames/project.fps;
 graph.push(streams.join("")+"amix=inputs="+streams.length+":normalize=0,apad,atrim=duration="+duration+",loudnorm=I=-18:TP=-3:LRA=8,aresample=48000,asplit=2[voice][control]");
 graph.push("[0:a][control]sidechaincompress=threshold=0.022:ratio=5:attack=15:release=280[bed]");
 graph.push("[bed][voice]amix=inputs=2:duration=first:normalize=0,loudnorm=I=-16:TP=-2.5:LRA=9,aresample=48000[mix]");
 execFileSync("ffmpeg",[...args,"-filter_complex",graph.join(";"),"-map","0:v:0","-map","[mix]","-t",String(duration),"-c:v","copy","-c:a","aac","-b:a","160k","-movflags","+faststart",output],{stdio:"inherit"});
 console.log(output);
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 assert(process.argv[2],"Supply a directory with one WAV per line");
 mix(process.argv[2],process.argv[3],process.argv[4]);
}
