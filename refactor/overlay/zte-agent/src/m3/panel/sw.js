// Retire the former dashboard's offline cache and service worker at the same URL.
self.addEventListener('install',()=>self.skipWaiting());
self.addEventListener('activate',event=>event.waitUntil((async()=>{
  await Promise.all((await caches.keys()).map(key=>caches.delete(key)));
  await self.clients.claim();
  await self.registration.unregister();
  for(const client of await self.clients.matchAll({type:'window'})){
    const url=new URL(client.url);
    if(url.origin===self.location.origin&&url.pathname.startsWith('/ui/'))await client.navigate(client.url);
  }
})()));
