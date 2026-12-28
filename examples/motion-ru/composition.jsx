import React,{useLayoutEffect,useRef,useState} from "react";
import {Composition,registerRoot,useCurrentFrame,useDelayRender} from "remotion";
import "./geometry.js";
import "./staging.js";
import "./scenes.js";

function measuredDraw(painter,frame){
 console.log("AIS_GEOMETRY "+JSON.stringify(painter.inspect(frame)));
}

function ClientFilm({board,direction,client}){
 const frame=useCurrentFrame();
 const canvas=useRef(null),paint=useRef(null);
 const {delayRender,continueRender,cancelRender}=useDelayRender();
 const [hold]=useState(()=>delayRender("Preparing type and composition"));
 useLayoutEffect(()=>{
  let active=true;
  document.fonts.ready.then(()=>{
   if(!active)return;
   paint.current=globalThis.createFilmPainter(canvas.current,board,direction,1920,false,client);
   measuredDraw(paint.current,frame);
   continueRender(hold);
  }).catch(cancelRender);
  return ()=>{active=false};
 },[hold]);
 useLayoutEffect(()=>{if(paint.current)measuredDraw(paint.current,frame)},[frame]);
 return <canvas ref={canvas} width={1920} height={1080}/>;
}
function Root(){
 return <Composition id="ClientFilm" component={ClientFilm} width={1920} height={1080} fps={30} durationInFrames={968}/>;
}
registerRoot(Root);
