// The renderer accepts a full snapshot or a batch of active turn updates.
import type { Channel as Stream } from '@tauri-apps/api/core'
type Snapshot = { projects:unknown[] | {updates:unknown[]}, version:string, selected?:string, saveError?:string }
type Core = typeof import('@tauri-apps/api/core')
type DictationEvent = {state:'requesting'|'listening'|'partial'|'segment'|'final'|'cancelled'|'error', text:string}
declare global {
  interface Window {
    __TAURI__: {core:Core}
    ionDesktop: { post:(route:string,data:unknown)=>Promise<unknown>, state:(etag?:string)=>Promise<Response>,
      release:(check:boolean,installVersion?:string,receive?:(progress:string)=>void)=>Promise<unknown>,
      restartAfterUpdate:()=>Promise<void>,
      subscribe:(refresh:()=>Promise<void>)=>void, media:(project:string,file:string)=>string,
      dictate?:(receive:(event:DictationEvent)=>void)=>Promise<void>,
      keepDictating?:()=>Promise<void>,
      endDictation?:(cancel:boolean)=>Promise<void> }
  }
}

const {invoke, Channel} = window.__TAURI__.core
function call<T>(cmd:string, args:Record<string,unknown>) {
  return invoke<T>(cmd, args).catch((reason: unknown)=>{throw new Error(String(reason))})
}
window.ionDesktop = {
  release(check,installVersion,receive) {
    const progress:Stream<string> = new Channel()
    if (receive) progress.onmessage = receive
    return call('release',{check,installVersion,progress})
  },
  restartAfterUpdate: () => call('restart_after_update',{}),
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
    // Paint the latest text once per frame. A notification storm must not
    // cause a round trip for every token or leave the last chunk unpainted.
    // WebKit can pause animation frames while a window is occluded.
    let frame = 0, timer = 0
    function flush(){
      if (frame) cancelAnimationFrame(frame)
      if (timer) clearTimeout(timer)
      frame = timer = 0
      void render()
    }
    stream.onmessage=()=>{
      if (frame || timer) return
      if (document.hidden) timer = window.setTimeout(flush,250)
      else frame = requestAnimationFrame(flush)
    }
    document.addEventListener('visibilitychange',flush)
    const subscribe = () => {
      void call('subscribe',{stream}).then(render,()=>{ setTimeout(subscribe,500); void render() })
    }
    subscribe()
    window.addEventListener('focus',flush)
  },
  media: (project,file) => 'ion-media://localhost/'+encodeURIComponent(project)+'/'+encodeURIComponent(file)
}
if (['darwin','linux'].some(os => document.documentElement?.classList.contains(os))) {
  window.ionDesktop.dictate = receive => {
    const stream = new Channel<DictationEvent>()
    stream.onmessage = receive
    return call<void>('dictate',{stream})
  }
  window.ionDesktop.keepDictating = () => call<void>('keep_dictating',{})
  window.ionDesktop.endDictation = cancel => call<void>('end_dictation',{cancel})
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
