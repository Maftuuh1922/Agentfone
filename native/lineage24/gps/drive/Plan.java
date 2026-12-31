package dev.gawai.gps;
/** A bounded one-shot run, no coordinates stored outside memory. */
final class Plan {
    final Route route;
    Plan(double[] a, boolean fixed) {
        if(a==null || a.length!=6 || !(a[4]<=120))throw new IllegalArgumentException();
        route=new Route(a[0],a[1],fixed?a[0]:a[2],fixed?a[1]:a[3],a[4],a[5]);
    }
    // 0 active; 1 send the endpoint; 2 already late, remove provider.
    int timeline(long elapsed){
        double end=1000*route.seconds;
        return elapsed<end?0:elapsed<end+1000?1:2;
    }
}
