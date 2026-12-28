// Import only known headings and term paragraphs. No execution or remote lookups.
import {readFileSync,writeFileSync,mkdirSync} from "node:fs";
import {join} from "node:path";
import {pathToFileURL} from "node:url";
const families=[
 ["Чувство вкуса","foundation"],["Advanced easing","timing"],["Morph,","form"],
 ["Hard cut","transition"],["Kinetic typography","type"],["Fast blur","optics"],
 ["Blending modes","compositing"],["UI animation","interface"],["Cinematography","camera"],
 ["Sound design","audio"],["Flat design motion","style"],["Art direction","direction"],
 ["3D motion design","space"],["Rigid body dynamics","physics"],["Instancing","procedural"],
 ["PBR materials","material"],["Character design","character"],["Environmental storytelling","environment"],
 ["Creative thinking","concept"]
];
export function catalog(source){
 let level;
 const records=new Map();
 for(const raw of source.split(/\r?\n/)){
  const line=raw.trim();
  if(line.startsWith("#"))level=line.match(/^### (Junior|Middle|Senior) Motion Designer$/)?.[1];
  if(!level)continue;
  const family=families.find(([prefix])=>line.startsWith(prefix))?.[1];
  if(!family)continue;
  for(const entry of line.replace(/\.$/,"").split(",")){
   const term=entry.trim().replace(/\s+/g," ");
   if(!term||term.length>110||/[<>@:\\`]/.test(term))continue;
   const key=term.toLowerCase(),row=records.get(key)??{term,families:[],levels:[]};
   if(!row.families.includes(family))row.families.push(family);
   if(!row.levels.includes(level))row.levels.push(level);
   records.set(key,row);
  }
 }
 return [...records.values()];
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 const [words,prompt]=process.argv.slice(2);
 const terms=catalog(readFileSync(words,"utf8"));
 const sections=[...readFileSync(prompt,"utf8").matchAll(/^## (\d+)\. (.+)$/gm)].map(m=>({number:Number(m[1]),title:m[2].trim()}));
 if(sections.length!==15||!sections.every((s,i)=>s.number===i+1)||!terms.length)throw Error("Unexpected document structure");
 const folder="checks/vocabulary";
 mkdirSync(folder,{recursive:true});
 writeFileSync(join(folder,"topics.json"),JSON.stringify(sections,null,2));
 for(const [,family] of families){
  const subset=terms.filter(t=>t.families.includes(family));
  if(!subset.length)throw Error("Missing "+family);
  writeFileSync(join(folder,family+".json"),JSON.stringify(subset,null,2));
 }
 console.log({unique:terms.length,families:families.length,sections:sections.length});
}
