import {prepare} from "./film.mjs";
import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const url=new URL("demo-data.js",import.meta.url);
const file=process.argv[2];
const demo=await prepare({topic:"AIS",brief:"+ais"});
const source="globalThis.aisDemo="+JSON.stringify(demo).replaceAll("<","\\u003c")+";\n";
if(file==="--check")assert.equal(readFileSync(url,"utf8").replaceAll("\r\n","\n"),source);
else if(!file)writeFileSync(url,source);
else {
 const {brand,...input}=JSON.parse(readFileSync(file,"utf8"));
 if(typeof brand!=="string"||!brand.trim()||/[\\/]/.test(brand))throw Error("Укажите короткое имя бренда");
 const props=await prepare({topic:brand,brief:"+recipe\n"+JSON.stringify(input)});
 const html=readFileSync(new URL("start.html",import.meta.url),"utf8");
 const standalone=html.replace(/<script src="([\w.-]+\.js)"><\/script>/g,(_,name)=>{
   const code=name==="demo-data.js"?"globalThis.aisDemo="+JSON.stringify(props).replaceAll("<","\\u003c")+";":readFileSync(new URL(name,import.meta.url),"utf8");
   return "<script>"+code.replaceAll(/<\/script/gi,"<\\/script")+"</script>";
 });
 writeFileSync("my-film.html",standalone,{flag:"wx"});
 console.log("Откройте my-film.html. Текст брифа включён в файл.");
}
