import {execFileSync} from "node:child_process";
import {resolve,dirname} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {statSync} from "node:fs";
const here=dirname(fileURLToPath(import.meta.url));
const run=(bin,args)=>execFileSync(bin,args,{cwd:here,stdio:["ignore","pipe","pipe"],encoding:"utf8",timeout:180000,maxBuffer:4e6});
export function evaluate(kind,input){
 if(!["motion","video","voice"].includes(kind))throw Error("kind");
 const file=resolve(input);
 const report={schema:1,kind,status:"REWORK",review:"pending"};
 try{
  if(!statSync(file).isFile())throw Error();
  const probe=JSON.parse(run("ffprobe",["-v","error","-protocol_whitelist","file","-format_whitelist","mov,matroska,webm,wav,mp3,flac,ogg,aac,avi","-show_streams","-show_format","-of","json",file]));
  const voice=kind==="voice";
  const stream=probe.streams.find(s=>s.codec_type===(voice?"audio":"video")&&!s.disposition?.attached_pic);
  if(!stream)throw Error();
  const durationMs=Math.round(Number(stream.duration??probe.format.duration)*1000);
  if(!Number.isSafeInteger(durationMs)||durationMs<=0)throw Error();
  report.durationMs=durationMs;
  const args=["-v","error","-xerror","-nostdin","-protocol_whitelist","file","-format_whitelist","mov,matroska,webm,wav,mp3,flac,ogg,aac,avi","-i",file,"-map","0:"+stream.index];
  if(voice){
   const data=run("ffmpeg",[...args,"-af","astats=metadata=1:reset=0,ametadata=print:key=lavfi.astats.Overall.Peak_level:file=-","-f","null","-"]);
   const peak=Number(data.trim().split("=").at(-1));
   if(!Number.isFinite(peak)||peak<=-60||peak>=0)return {...report,reason:"level"};
   report.peakDb=Math.round(peak*100)/100;
  }else{
   const data=run("ffmpeg",[...args,"-progress","pipe:1","-f","null","-"]);
   const frames=Number([...data.matchAll(/^frame=(\d+)/gm)].at(-1)?.[1]);
   if(!Number.isSafeInteger(frames)||frames<2)throw Error();
   Object.assign(report,{frames,width:stream.width,height:stream.height});
   if(kind==="motion"){
    try{
     const log=run(process.execPath,["verify.mjs",file]);
     const match=log.match(/Mix ([-.\d]+) LUFS ([-.\d]+) dBTP/);
     report.lufs=Number(match[1]);report.truePeak=Number(match[2]);
    }catch{return {...report,reason:"ais-scene-or-mix"}}
   }
  }
  return {...report,status:"TECHNICAL_PASS"};
 }catch{return {...report,reason:"input-or-decoder"}}
}
export function share(report,issue,confirm,execute=run){
 if(!/^[1-9]\d{0,8}$/.test(issue)||confirm!=="--publish")throw Error("Укажите номер Issue и --publish");
 const body="AIS · self-reported · local technical check\n\n```json\n"+JSON.stringify(report,null,2)+"\n```";
 return execute("gh",["issue","comment",issue,"--repo","DotNotFact/ais","--body",body]);
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 const [kind,path,flag,issue,confirm,...rest]=process.argv.slice(2);
 const report=evaluate(kind,path);
 console.log(JSON.stringify(report,null,2));
 if(flag!==undefined){
  if(flag!=="--issue"||rest.length)throw Error("Ожидается --issue N --publish");
  console.log(share(report,issue,confirm));
 }
 if(report.status!=="TECHNICAL_PASS")process.exitCode=1;
}
