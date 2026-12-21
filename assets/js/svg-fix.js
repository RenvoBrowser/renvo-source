// Servo disegna ogni <svg> in linea come un'immagine separata: copia il sottoalbero e lo passa
// al rasterizzatore, senza gli stili della pagina. Così `currentColor` diventa nero, le
// variabili CSS non si risolvono e `xlink:href` non trova i simboli. Qui si scrivono negli
// attributi i valori già calcolati dalla pagina, poi si tocca un attributo della radice per
// far rifare la copia.
(function(){
if(window.__renvoSvgFix)return;window.__renvoSvgFix=1;
var XL='http://www.w3.org/1999/xlink',done=new WeakMap(),watched=new WeakSet(),VAR=/var\(\s*(--[\w-]+)\s*(?:,([^()]*))?\)/g;
function vars(el,v){var cs=null;return v.replace(VAR,function(m,n,fb){cs=cs||getComputedStyle(el);var x=cs.getPropertyValue(n).trim();return x||(fb||'').trim()})}
function fix(s,force){
 try{
  var cs=getComputedStyle(s);if(!cs||cs.display==='none')return;
  var c=cs.color;if(!force&&done.get(s)===c)return;done.set(s,c);
  var changed=false;
  if(c&&s.getAttribute('color')!==c){s.setAttribute('color',c);changed=true}
  var list=s.querySelectorAll('[style*="var("],use'),i,e,v;
  var st=s.getAttribute('style');if(st&&st.indexOf('var(')>=0){s.setAttribute('style',vars(s,st));changed=true}
  for(i=0;i<list.length;i++){e=list[i];
   if(e.localName==='use'){if(!e.getAttribute('href')){v=e.getAttributeNS(XL,'href')||e.getAttribute('xlink:href');if(v){e.setAttribute('href',v);changed=true}}}
   v=e.getAttribute('style');if(v&&v.indexOf('var(')>=0){e.setAttribute('style',vars(e,v));changed=true}}
  // icona senza alcun riempimento esplicito: nei siti il colore arriva dal CSS (fill: currentColor),
  // che la copia perde; si usa il colore del testo invece del nero.
  if(!s.hasAttribute('fill')&&!s.querySelector('[fill],[style*="fill"],style')&&!(st&&st.indexOf('fill')>=0)){s.setAttribute('fill','currentColor');changed=true}
  if(changed)s.setAttribute('data-renvo-svg','1');
 }catch(x){}
}
function outer(s){var p=s.parentElement;return !(p&&p.closest&&p.closest('svg'))}
function scan(root,force){
 var a=root.querySelectorAll('svg'),i;for(i=0;i<a.length&&i<3000;i++)if(outer(a[i]))fix(a[i],force);
 if(root.querySelector('*')&&(window.customElements||root!==document)){var h=root.querySelectorAll('*');
  for(i=0;i<h.length&&i<20000;i++){var sr=h[i].shadowRoot;if(sr){watch(sr);scan(sr,force)}}}
}
var t=0;function later(){if(t)return;t=setTimeout(function(){t=0;scan(document,false)},200)}
function watch(r){if(watched.has(r))return;watched.add(r);try{new MutationObserver(later).observe(r,{childList:true,subtree:true})}catch(x){}}
function start(){watch(document);scan(document,false);setTimeout(function(){scan(document,true)},1000);setTimeout(function(){scan(document,true)},3000)}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',start);else start();
addEventListener('load',function(){scan(document,true)});
})();
