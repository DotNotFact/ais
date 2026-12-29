import {prepare} from "./film.mjs";
import {jobs} from "./jobs.mjs";
import {plan} from "./brief.mjs";
import {readFileSync} from "node:fs";
try{
 const {recipe,expected}=JSON.parse(readFileSync(0,"utf8"));
 const props=await prepare({topic:"Демо",brief:"+recipe\n"+JSON.stringify(recipe)});
 if(props.client.stage!==expected)throw Error("recipe: неверная постановка для темы");
 if([props.client.product,...props.client.labels,props.client.cta].some(x=>/[0-9«»]/.test(x)))
  throw Error("recipe: в тестовом задании нет чисел и названий, убери их");
 const orders=jobs(props.direction),brief=plan(props);
 console.log(JSON.stringify({ok:true,stage:props.client.stage,scenes:brief.pages.length,jobs:orders.length,revision:brief.revision}));
}catch(e){
 console.log(JSON.stringify({ok:false,issue:e.message.startsWith("recipe:")?e.message:"invalid plan"}))
}
