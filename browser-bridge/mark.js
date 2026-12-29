chrome.action.onClicked.addListener(tab => chrome.scripting.executeScript({
 target:{tabId:tab.id},func:()=>{
  if(globalThis.voiceClear){ globalThis.voiceClear(); return; }
  const marked=[];
  let n=0;
  const clear=()=>{
   for(const [el,old,name,badge] of marked){
    if(el.getAttribute('aria-label')===name){
     if(old===null) el.removeAttribute('aria-label'); else el.setAttribute('aria-label',old);
    }
    badge.remove();
   }
   window.removeEventListener('scroll',clear,true);
   window.removeEventListener('resize',clear);
   clearTimeout(timer);
   delete globalThis.voiceClear;
  };
  for(const el of document.querySelectorAll('a[href],button,[role=button],[role=tab],input[type=checkbox],select')){
   const r=el.getBoundingClientRect(), x=r.left+r.width/2, y=r.top+r.height/2;
   if(!el.contains(document.elementFromPoint(x,y)) || el.matches(':disabled,[aria-disabled=true],[aria-labelledby]')) continue;
   const old=el.getAttribute('aria-label'), label=(old||el.innerText||el.title||'').trim();
   if(!label || label.length>110 || el.matches('select')) continue;
   const id='VO'+(++n), name=id+' '+label;
   const badge=document.createElement('span');
   badge.textContent=id;
   badge.setAttribute('aria-hidden','true');
   badge.style.cssText='position:fixed;pointer-events:none;z-index:2147483647;font: bold 14px sans-serif;color:white;background:#263699;padding:2px;left:'+Math.max(0,r.left)+'px;top:'+Math.max(0,r.top-12)+'px';
   el.setAttribute('aria-label',name);
   document.body.append(badge);
   marked.push([el,old,name,badge]);
   if(n===80)break;
  }
  const timer=setTimeout(clear,60000);
  globalThis.voiceClear=clear;
  window.addEventListener('scroll',clear,true); window.addEventListener('resize',clear);
 }
}));
