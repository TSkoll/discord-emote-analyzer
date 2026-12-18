import { AppPage } from "@/components/Page";
import { NotFoundView } from "@/components/States";

export function NotFoundPage() {
  return (
    <AppPage>
      <NotFoundView
        title="PAGE NOT FOUND"
        message="This address doesn't match any page in the analyzer. Head back to the server list to pick a server or snapshot."
      />
    </AppPage>
  );
}
