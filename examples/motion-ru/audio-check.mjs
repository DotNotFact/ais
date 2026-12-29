import {execFileSync} from "node:child_process";
import {join} from "node:path";
import {readFileSync} from "node:fs";
import {createHash} from "node:crypto";

// Listening windows belong to the exact edit. A MIDI guide is not an
// observation of the vocalist on a generated recording.
export function vocalMap(sha){
 if(sha==="4380d36e97f264d8dce2a092dffca328cc37d150298a78f3dd4fd45fa7606887")
  return [{start:.22,end:4.65,syllable:"Лови, лови, пока горит",basis:"audition-window"},
          {start:26.45,end:29.8,syllable:"Тот самый кадр, что внутри",basis:"audition-window"}];
 return JSON.parse(readFileSync(new URL("./audio-production/syllables.json",import.meta.url),"utf8"))
  .map(note=>({...note,basis:"guide"}));
}

// Frame-aligned RMS from mono PCM, independent of encoded MP4 loudness.
export function levels(pcm,frames){
 const samples=1600; // 48 kHz at 30 fps
 if(pcm.length<(frames-1)*samples*2)throw Error("Short audio");
 const out=[];
 for(let f=0;f<frames;f++){
  let sum=0;
  for(let n=f*samples;n<Math.min(pcm.length/2,(f+1)*samples);n++){
   const v=pcm.readInt16LE(n*2)/32768;
   sum+=v*v;
  }
  out.push(Math.round(100*Math.max(-120,10*Math.log10(sum/samples)))/100);
 }
 return out;
}
export function checkVoice(file){
 const pcm=execFileSync("ffmpeg",["-nostdin","-v","error","-f","wav","-i",file,
  "-t","32.267","-ac","1","-ar","48000","-f","s16le","pipe:1"],{windowsHide:true,timeout:30000,maxBuffer:5000000});
 const frames=Math.floor(pcm.length/3200);
 if(frames<3||levels(pcm,frames).filter(db=>db>-60).length<3)throw Error("REWORK: silent voice stem");
}
export function audioReport(song,voice,lines,clock,vocal=[]){
 const rejects=[];
 const speech=[];
 for(const {start,end,text=""} of lines){
  if(!Number.isInteger(start)||!Number.isInteger(end)||start<0||end<=start||end>voice.length)
   throw Error("Invalid speech window");
  const clip=voice.slice(start,end);
  if(!clip.every(Number.isFinite))throw Error("Invalid speech levels");
  const active=clip.filter(db=>db>-60).length;
  const vowels=(text.match(/[аеёиоуыэюя]/giu)??[]).length;
  const first=clip.findIndex(db=>db>-60),last=clip.findLastIndex(db=>db>-60);
  if(!active)rejects.push("silent speech at "+start);
  else if(text&&end-start>=6&&active<3)rejects.push("isolated transient instead of speech at "+start);
  speech.push({start,end,text,activeFrames:active,onset:first<0?null:start+first,
   offset:last<0?null:start+last+1,russianVowels:vowels,
   review:"Listen for stress, intelligibility and a consistent speaker"});
 }
 if(Math.max(...song)<=-60)rejects.push("silent song");
 for(const note of vocal){
  const start=Math.round(note.start*30),end=Math.round(note.end*30);
  if(Math.max(...voice.slice(start,end))>-50)rejects.push("speech overlaps singing at "+start);
  if(Math.max(...song.slice(start,end))<=-60)rejects.push("silent music at "+start);
 }
 const contacts=Object.entries(clock).map(([id,a])=>{
  const c=a.contact;
  if(!Number.isInteger(c)||c<1||c>=song.length||c>=voice.length)throw Error("Invalid audio contact "+id);
  const locked=a.beat==="bass"||a.beat==="attack";
  const radius=locked?1:3;
  let peak=c;
  for(let i=Math.max(1,c-radius);i<=Math.min(song.length-1,c+radius);i++){
   if(song[i]<=-60)continue;
   if(song[peak]<=-60||song[i]-song[i-1]>song[peak]-song[peak-1])peak=i;
  }
  const riseDb=+(song[peak]-song[peak-1]).toFixed(2);
  if(!Number.isFinite(riseDb)||riseDb<=0||song[peak]<=-60||locked&&riseDb<1)
   rejects.push("no attack near "+id+" at "+c);
  return {id,contact:c,beat:a.beat??'unmeasured',relativeRiseFrame:peak-c,riseDb,voiceDb:voice[c]};
 });
 return {rejects,contacts,song,voice,speech};
}
export function checkSung(dir,board){
 const read=name=>levels(execFileSync("ffmpeg",["-nostdin","-v","error","-f","wav","-i",join(dir,"audio",name+".wav"),
  "-ac","1","-ar","48000","-f","s16le","pipe:1"],{windowsHide:true,timeout:30000,maxBuffer:5000000}),board.frames);
 return audioReport(read("song"),read("voice"),
  JSON.parse(readFileSync(new URL("./audio-production/narration-sung-cut.json",import.meta.url),"utf8")),board.clock,
  vocalMap(createHash("sha256").update(readFileSync(join(dir,"audio","song.wav"))).digest("hex")));
}
