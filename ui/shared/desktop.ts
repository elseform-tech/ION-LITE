// The same renderer runs against the Electron oracle and this narrow IPC boundary.
import type { Channel as Stream } from '@tauri-apps/api/core'
type Snapshot = { projects:unknown[], version:string, selected?:string, saveError?:string }
type Core = typeof import('@tauri-apps/api/core')
declare global {
  interface Window {
    __TAURI__: {core:Core}
    ionDesktop: { post:(route:string,data:unknown)=>Promise<unknown>, state:(etag?:string)=>Promise<Response>,
      subscribe:(refresh:()=>Promise<void>)=>void, media:(project:string,file:string)=>string }
  }
}

const {invoke, Channel} = window.__TAURI__.core
function call<T>(cmd:string, args:Record<string,unknown>) {
  return invoke<T>(cmd, args).catch((reason: unknown)=>{throw new Error(String(reason))})
}
window.ionDesktop = {
  post: (route,data) => call('update',{route:'/api/'+route, data}),
  async state(etag){
    const value = await call<Snapshot|null>('snapshot',{etag:etag??null})
    if (!value) return new Response(null,{status:304})
    const headers = new Headers({'ETag':value.version})
    if(value.selected)headers.set('X-Ion-Project',value.selected)
    if(value.saveError)headers.set('X-Ion-Save-Error',value.saveError)
    return Response.json(value.projects,{headers})
  },
  subscribe(refresh){
    // Each event invalidates the previous view. Collapse bursts while a snapshot is in flight.
    const stream:Stream<number> = new Channel()
    let busy=false,dirty=false
    const render=async()=>{
      dirty=true
      if(busy)return
      busy=true
      try{while(dirty){dirty=false;await refresh()}}finally{busy=false}
    }
    stream.onmessage=render
    void call('subscribe',{stream}).then(render).catch(()=>setTimeout(render,500))
    window.addEventListener('focus',render)
  },
  media: (project,file) => 'ion-media://localhost/'+encodeURIComponent(project)+'/'+encodeURIComponent(file)
}
if (!Element.prototype.moveBefore) {
  Element.prototype.moveBefore = function(node, child){ this.insertBefore(node,child) }
}
document.addEventListener('click', event=>{
  const link=event.target instanceof Element && event.target.closest('a[href]')
  if(link instanceof HTMLAnchorElement && ['http:','https:'].includes(link.protocol)){
    event.preventDefault()
    void call('external',{url:link.href})
  }
})
