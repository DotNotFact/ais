import {prepare} from "./film.mjs";
import {jobs} from "./jobs.mjs";
import {plan} from "./brief.mjs";
import {readFileSync} from "node:fs";
import {assess} from "./patterns.mjs";
try{
 const {recipe,expected,topic}=JSON.parse(readFileSync(0,"utf8"));
 const props=await prepare({topic:"Демо",brief:"+recipe\n"+JSON.stringify(recipe)});
 const report=assess(topic,recipe.roles,props.client);
 if(!report.ok)throw Error("recipe: "+report.issues.join("; "));
 if(report.pattern!==expected)throw Error("recipe: неверная схема для темы");
 if([props.client.product,...props.client.labels,props.client.cta].some(x=>/[0-9«»]/.test(x)))
  throw Error("recipe: в тестовом задании нет чисел и названий, убери их");
 const orders=jobs(props.direction),brief=plan(props);
 console.log(JSON.stringify({ok:true,pattern:report.pattern,stage:props.client.stage,scenes:brief.pages.length,jobs:orders.length,revision:brief.revision}));
}catch(e){
 console.log(JSON.stringify({ok:false,issue:e.message.startsWith("recipe:")?e.message:"invalid plan"}))
}
