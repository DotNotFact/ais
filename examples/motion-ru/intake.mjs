// Public HTTPS only. DNS is checked once and the validated IPv4 is pinned for TLS.
import {lookup} from "node:dns/promises";
import {get} from "node:https";
import {isIP,BlockList} from "node:net";
import {load} from "cheerio";
import {createHash} from "node:crypto";
import {expandRoles} from "./patterns.mjs";

const denied=new BlockList();
for(const cidr of ["0.0.0.0/8","10.0.0.0/8","100.64.0.0/10","127.0.0.0/8","169.254.0.0/16","172.16.0.0/12","192.0.0.0/24","192.0.2.0/24","192.88.99.0/24","192.168.0.0/16","198.18.0.0/15","198.51.100.0/24","203.0.113.0/24","224.0.0.0/3"]){
 const [addr,len]=cidr.split("/");denied.addSubnet(addr,+len);
}
export function publicIP(ip){
 return isIP(ip)===4&&!denied.check(ip);
}
export function siteUrl(line){
 let u;
 try{u=new URL(line)}catch{throw Error("Некорректный адрес сайта")}
 if(u.protocol!=="https:"||u.port||u.username||u.password||u.search||u.hash||
    !/^[a-z0-9.-]+\.[a-z]{2,63}$/.test(u.hostname)||isIP(u.hostname)||
    /(?:^|\.)(?:localhost|local|internal|onion)$/.test(u.hostname))throw Error("Нужен публичный HTTPS без параметров");
 return u;
}
async function page(u){
 const ips=await lookup(u.hostname,{family:4,all:true});
 if(!ips.length||!ips.every(x=>publicIP(x.address)))throw Error("Недоступный адрес");
 return new Promise((ok,fail)=>{
  const req=get(u,{agent:false,family:4,autoSelectFamily:false,
   servername:u.hostname,lookup:(_host,_options,done)=>done(null,ips[0].address,4),
   signal:AbortSignal.timeout(12000),headers:{Accept:"text/html","Accept-Encoding":"identity","User-Agent":"AIS-brief/1.0"}
  },res=>{
   if(res.statusCode!==200||!/^text\/html\b/i.test(res.headers["content-type"]??"")){
    res.destroy();fail(Error("Нужен прямой адрес HTML без перенаправления"));return;
   }
   const chunks=[];let size=0;
   res.on("data",b=>{size+=b.length;if(size>1_500_000){res.destroy();fail(Error("HTML больше 1,5 МБ"))}else chunks.push(b)});
   res.on("error",fail);res.on("aborted",()=>fail(Error("Загрузка прервана")));
   res.on("end",()=>ok(Buffer.concat(chunks).toString("utf8")));
  });
  req.on("error",fail);
 });
}
const clean=s=>String(s??"").replace(/[\p{Cc}\p{Cf}]/gu," ").replace(/\s+/g," ").trim();
function fit(s,n){
 const value=clean(s);
 return value.length<=n?value:value.slice(0,n+1).replace(/\s+\S*$/,"").slice(0,n);
}
export function extract(html){
 const $=load(html);
 $("script,style,svg,noscript,template,nav,footer,iframe,form,[hidden],[aria-hidden=true]").remove();
 const meta=key=>clean($('meta[property="og:'+key+'"]').first().attr("content"));
 return {brand:meta("site_name")||clean($("title").first().text()).split(/[|—–:]/)[0],
  product:clean($("h1").first().text())||meta("title"),
  labels:[...new Set($("h2,h3").toArray().map(el=>clean($(el).text())).filter(t=>t.length>=3&&t.length<=36))].slice(0,6),
  cta:clean($("main a,main button").filter((_i,e)=>/заказать|смотреть|начать|подобрать|выбрать|узнать|попробовать/i.test($(e).text())).first().text()),
  color:/^#[0-9a-f]{6}$/i.test($('meta[name="theme-color"]').attr("content")??"")?$('meta[name="theme-color"]').attr("content"):null};
}
import "./staging.js";
export async function planFilm({topic,brief},read=page){
 if(typeof brief!=="string"||Array.from(brief).length>4000||!clean(topic))throw Error("Проверьте тему и бриф до 4000 символов");
 // An untrusted model supplies copy only. Its text never re-enters the
 // URL, attachment or publication directive parser.
 if(brief.trimStart().startsWith("+recipe")){
  const raw=brief.trim().slice(7).trim();
  let recipe;
  try{recipe=JSON.parse(raw)}catch{throw Error("recipe: ожидается один объект JSON")}
  recipe=expandRoles(recipe);
  if(!recipe||!["cta,labels,product","cta,labels,product,stage","cta,labels,product,staging"].includes(Object.keys(recipe).sort().join(",")))
   throw Error("recipe: только product, labels, cta, stage или staging");
  if("stage" in recipe&&(typeof recipe.stage!=="string"||!AISStage.ids.includes(recipe.stage)))
   throw Error("recipe: stage — story, craft или interface");
  function field(key,value,limit){
   if(typeof value!=="string"||!clean(value)||clean(value).length>limit||
      /[\p{Cc}\p{Cf}<>|]|https?:|^\s*\+/iu.test(value))
    throw Error("recipe: "+key+" — текст до "+limit+" знаков без команд и ссылок");
   return clean(value)
  }
  const brand=field("brand",clean(topic).split(/[\\/]/).at(-1),19);
  const product=field("product",recipe.product,33),cta=field("cta",recipe.cta,22);
  if(!Array.isArray(recipe.labels)||recipe.labels.length!==6)throw Error("recipe: нужны шесть подписей");
  const labels=recipe.labels.map((v,i)=>field("labels["+i+"]",v,12));
  if(new Set(labels.map(x=>x.toLowerCase())).size!==6)throw Error("recipe: подписи повторяются");
  const seed=createHash("sha256").update(brand+product).digest().readUInt32LE();
  return {brand,product,host:"",labels,cta,accent:"#103dff",seed,voice:false,song:false,...(recipe.stage?{stage:recipe.stage}:{}),...("staging" in recipe?{staging:AISStage.score("story",recipe.staging)}:{})};
 }
 const lines=brief.split(/\r?\n/).map(clean).filter(Boolean);
 const stems=lines.filter(x=>["+voice","+song"].includes(x));
 const content=lines.filter(x=>!stems.includes(x));
 let web={},host="";
 if(/^https?:/i.test(content[0])){
  const url=siteUrl(content.shift());host=url.hostname;
  web=extract(await read(url));
  if(!web.product&&!content.length)throw Error("Не найден заголовок. Добавьте описание после ссылки");
 }
 if(!content.length&&!web.product)throw Error("Нужно сообщение или ссылка");
 // Expand the compact form only after URL and audio directives have been read.
 if(!host&&content.length===1){
  const compact=/^(.+?):\s+([^→]+?)\s+→\s+([^→]+)$/u.exec(content[0]);
  if(compact){
   const [,title,list,call]=compact;
   const items=list.split(/[,|]/u).map(clean);
   if(items.length!==6||items.some(x=>!x||x.length>12)||new Set(items.map(x=>x.toLowerCase())).size!==6)
    throw Error("Для короткого брифа нужны шесть разных подписей до 12 знаков через запятую");
   if(title.trim().length>33||call.length>22)
    throw Error("Для короткого брифа сократите заголовок до 33 знаков и призыв до 22");
   content.splice(0,1,title,items.join("|"),call);
  }
 }
 const brand=fit(web.brand||clean(topic).split(/[\\/]/).at(-1),19);
 const product=fit(content[0]||web.product,33);
 const labels=(content[1]?.split("|")||web.labels||[]).map(t=>fit(t,18)).filter(Boolean).slice(0,6);
 const cta=fit(content[2]||web.cta||"Узнать больше",22);
 if(!brand||!product||content.length>3)throw Error("Оставьте до трёх строк после ссылки — заголовок, тезисы и призыв");
 const seed=createHash("sha256").update(brand+product).digest().readUInt32LE();
 return {brand,product,host,labels,cta,accent:web.color??"#103dff",seed,voice:stems.includes("+voice"),song:stems.includes("+song")};
}
